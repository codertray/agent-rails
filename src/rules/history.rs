use super::*;
use std::{
    io::{BufRead, BufReader, Read},
    process::{Command, Stdio},
};

#[derive(Default)]
pub(super) struct History {
    pub tracked: BTreeSet<String>,
    pub changed: BTreeSet<String>,
    pub old: BTreeMap<String, String>,
    pub staged: BTreeMap<String, String>,
}
fn command(root: &Path) -> Command {
    let mut git = Command::new("git");
    git.current_dir(root)
        .arg("--no-optional-locks")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    git
}
pub(super) fn output(root: &Path, args: &[&str]) -> Result<String> {
    let out = command(root).args(args).output()?;
    ensure!(out.status.success(), "Git failed");
    Ok(String::from_utf8(out.stdout)?)
}

fn entries(list: &str, tree: bool) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    for row in list.split_terminator('\0') {
        let (meta, path) = row.split_once('\t').context("git entry")?;
        if meta.starts_with("160000") {
            continue;
        }
        let oid = meta
            .split_whitespace()
            .nth(if tree { 2 } else { 1 })
            .context("git object")?;
        ensure!(oid.bytes().all(|b| b.is_ascii_hexdigit()));
        result.insert(path.into(), oid.into());
    }
    Ok(result)
}
fn blobs(root: &Path, files: BTreeMap<String, String>) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    if files.is_empty() {
        return Ok(result);
    }
    let mut git = command(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = git.stdin.take().context("stdin")?;
    let mut reader = BufReader::new(git.stdout.take().context("stdout")?);
    let read = (|| -> Result<()> {
        for (name, id) in files {
            writeln!(stdin, "{id}")?;
            let mut line = String::new();
            reader.read_line(&mut line)?;
            let size = line
                .split_whitespace()
                .nth(2)
                .context("missing blob")?
                .parse::<usize>()?;
            let mut data = vec![0; size + 1];
            reader.read_exact(&mut data)?;
            result.insert(name, String::from_utf8_lossy(&data[..size]).into_owned());
        }
        Ok(())
    })();
    drop(stdin);
    drop(reader);
    ensure!(git.wait()?.success());
    read?;
    Ok(result)
}
impl History {
    pub fn read(root: &Path, tracked_only: bool) -> Result<Self> {
        if !root.ancestors().any(|p| p.join(".git").exists()) {
            ensure!(!tracked_only);
            return Ok(Self::default());
        }
        let index = entries(
            &output(root, &["ls-files", "--stage", "-z", "--", "."])?,
            false,
        )?;
        let tracked = index.keys().cloned().collect();
        if tracked_only {
            return Ok(Self {
                tracked,
                staged: blobs(root, index)?,
                ..Self::default()
            });
        }
        let mut changed = BTreeSet::new();
        let staged_names = output(
            root,
            &[
                "diff",
                "--cached",
                "--relative",
                "--no-renames",
                "--name-only",
                "-z",
                "--",
                ".",
            ],
        )?;
        changed.extend(staged_names.split_terminator('\0').map(String::from));
        let mut old = BTreeMap::new();
        let head = command(root)
            .args(["rev-parse", "--verify", "--quiet", "HEAD"])
            .output()?;
        if head.status.success() {
            let diff = output(
                root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "--relative",
                    "--name-only",
                    "-z",
                    "HEAD",
                    "--",
                    ".",
                ],
            )?;
            changed.extend(diff.split_terminator('\0').map(String::from));
            if !changed.is_empty() {
                let mut before = entries(
                    &output(root, &["ls-tree", "-r", "-z", "HEAD", "--", "."])?,
                    true,
                )?;
                before.retain(|k, _| changed.contains(k));
                old = blobs(root, before)?;
            }
        } else {
            ensure!(head.status.code() == Some(1));
            changed.extend(index.keys().cloned())
        }
        let other = output(
            root,
            &[
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                ".",
            ],
        )?;
        changed.extend(other.split_terminator('\0').map(String::from));
        let mut staged = blobs(
            root,
            staged_names
                .split_terminator('\0')
                .filter_map(|k| index.get(k).map(|id| (k.into(), id.clone())))
                .collect(),
        )?;
        for name in staged_names.split_terminator('\0') {
            staged.entry(name.to_string()).or_default();
        }
        Ok(Self {
            tracked,
            changed,
            old,
            staged,
        })
    }
}
