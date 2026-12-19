use super::*;
use anyhow::Context as _;
use std::{
    io::{Read, Seek},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, PartialEq)]
pub enum Lane {
    Fast,
    Deep,
}
pub enum Status {
    Clean,
    Findings,
}
pub struct AdapterResult {
    pub status: Status,
    pub diagnostics: Vec<Value>,
}
pub struct Context<'a> {
    pub root: &'a Path,
    pub file: &'a str,
}
pub trait LinterAdapter {
    fn lane(&self) -> Lane;
    fn supports_single_file(&self) -> bool;
    fn probe(&self, root: &Path) -> Result<()>;
    fn run(&self, ctx: Context) -> Result<AdapterResult>;
}
pub struct Tool(pub String);
fn execute(
    root: &Path,
    name: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(i32, String, String)> {
    let mut out = tempfile::tempfile()?;
    let mut err = tempfile::tempfile()?;
    let mut child = Command::new(name)
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().context("adapter crash")?;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            child.wait()?;
            anyhow::bail!("timeout")
        }
        thread::sleep(Duration::from_millis(2))
    };
    let read = |f: &mut fs::File| -> Result<String> {
        f.rewind()?;
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        Ok(s)
    };
    Ok((code, read(&mut out)?, read(&mut err)?))
}
impl LinterAdapter for Tool {
    fn lane(&self) -> Lane {
        if matches!(self.0.as_str(), "swiftc" | "xcodebuild") {
            Lane::Deep
        } else {
            Lane::Fast
        }
    }
    fn supports_single_file(&self) -> bool {
        self.lane() == Lane::Fast
    }
    fn probe(&self, root: &Path) -> Result<()> {
        let name = self.0.as_str();
        let expected = match name {
            "swiftlint" => "0.65.1",
            "biome" => "2.6.11",
            "markuplint" => {
                let (code, v, _) = execute(root, "node", &["--version"], Duration::from_secs(2))?;
                ensure!(
                    code == 0
                        && v.trim_start_matches('v')
                            .split('.')
                            .next()
                            .unwrap()
                            .parse::<usize>()?
                            >= 24
                );
                "5.10.0"
            }
            "xcodebuild" | "swiftc" => "",
            _ => anyhow::bail!("unsupported tool"),
        };
        let (code, v, _) = execute(
            root,
            name,
            &[if name == "xcodebuild" {
                "-version"
            } else {
                "--version"
            }],
            Duration::from_secs(5),
        )?;
        ensure!(
            code == 0
                && !v.is_empty()
                && (expected.is_empty()
                    || v.split_whitespace()
                        .any(|x| x.trim_start_matches('v') == expected))
        );
        Ok(())
    }
    fn run(&self, ctx: Context) -> Result<AdapterResult> {
        let name = self.0.as_str();
        let file = ctx.file;
        let safe = if file.starts_with('-') {
            format!("./{file}")
        } else {
            file.into()
        };
        let mut args = match name {
            "swiftlint" => vec!["lint", "--reporter", "json", &safe],
            "biome" => vec!["lint", "--reporter=json", "--max-diagnostics=none", &safe],
            "markuplint" => vec![&safe, "--format", "JSON"],
            "xcodebuild" => vec!["build"],
            "swiftc" => vec!["-typecheck", &safe],
            _ => anyhow::bail!("unsupported"),
        };
        if name == "swiftc" && file.is_empty() {
            args.pop();
        }
        let (code, out, err) = execute(
            ctx.root,
            name,
            &args,
            Duration::from_secs(if self.supports_single_file() { 10 } else { 120 }),
        )?;
        let ds = if self.lane() == Lane::Deep {
            let re = regex::Regex::new(r"(?m)^(.+?):(\d+):(\d+): (error|warning):")?;
            let mut ds = vec![];
            for m in re.captures_iter(&format!("{out}\n{err}")) {
                let path = Path::new(&m[1]);
                let path = path.strip_prefix(ctx.root).unwrap_or(path);
                ds.push(diag(
                    name,
                    path.to_str().context("path")?,
                    m[2].parse()?,
                    m[3].parse()?,
                    &m[4],
                    "compiler",
                )?)
            }
            if ds.is_empty()
                && err
                    .lines()
                    .chain(out.lines())
                    .any(|l| l.starts_with("error: ") || l.starts_with("xcodebuild: error: "))
            {
                let mut d = diag(name, "package", 1, 1, "error", "compiler")?;
                for k in ["file", "line", "column", "end_line", "end_column"] {
                    d[k] = Value::Null
                }
                ds.push(d);
            }
            ensure!(
                code == 0 || matches!(code, 1 | 65) && ds.iter().any(|d| d["severity"] == "error")
            );
            ds
        } else {
            let ds = parse(name, &out, file, &fs::read_to_string(ctx.root.join(file))?)?;
            ensure!(
                code == 0
                    || matches!((name, code), ("swiftlint", 2) | ("biome" | "markuplint", 1))
                        && !ds.is_empty()
            );
            ds
        };
        Ok(AdapterResult {
            status: if ds.is_empty() {
                Status::Clean
            } else {
                Status::Findings
            },
            diagnostics: ds,
        })
    }
}
mod reports;
pub use reports::import;
use reports::{diag, parse};
pub(crate) fn run(
    root: &Path,
    idx: &Index,
    key: &str,
    c: &rules::Config,
    lane: &str,
    ds: &mut Vec<Value>,
) -> Result<()> {
    for (name, on) in &c.linters {
        ensure!(matches!(
            name.as_str(),
            "swiftlint" | "biome" | "markuplint" | "swiftc" | "xcodebuild"
        ));
        let t = Tool(name.clone());
        if !on
            || matches!(
                (lane, t.lane()),
                ("deep", Lane::Fast) | ("fast", Lane::Deep)
            )
        {
            continue;
        }
        ensure!(t.lane() == Lane::Fast || c.trust);
        t.probe(root)
            .with_context(|| format!("Required linter {name} is unavailable or incompatible"))?;
        if name == "xcodebuild" {
            ds.extend(t.run(Context { root, file: "" })?.diagnostics);
            continue;
        }
        for f in idx.files.values() {
            if !key.is_empty() && key != f.file
                || c.languages
                    .as_ref()
                    .is_some_and(|v| !v.contains(&f.language))
            {
                continue;
            }
            if match name.as_str() {
                "swiftlint" | "swiftc" => f.file.ends_with(".swift"),
                "biome" => matches!(f.language.as_str(), "javascript" | "typescript" | "html"),
                _ => f.language == "html",
            } {
                ds.extend(
                    t.run(Context {
                        root,
                        file: &f.file,
                    })?
                    .diagnostics,
                )
            }
        }
    }
    Ok(())
}
