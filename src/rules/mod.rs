use super::*;
use std::io::Write;
macro_rules! pattern {
    ($pattern:literal) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("valid rule pattern"));
        &*RE
    }};
}
mod banned_slop_suffixes;
mod max_file_lines;
mod max_identifier_length;
pub(crate) mod xcode_settings;
const LANGS: [&str; 6] = ["swift", "javascript", "typescript", "html", "go", "rust"];
mod settings;
pub(crate) use settings::Config;
use settings::*;
mod history;
mod review;
mod syntax;
use review::*;
mod duplicate_code;
mod html_accessibility;
pub(crate) mod paths;
pub(crate) mod private_data;
mod sibling_folders;
#[derive(Default)]
struct Params {
    lines: Option<usize>,
    length: Option<usize>,
    suffixes: Vec<String>,
    xcode: bool,
}
impl Config {
    fn params(&self, lang: &str) -> Result<Params> {
        let local = self.local(lang);
        let (mut lines, mut length, mut suffixes) = (
            250,
            if lang == "swift" { 40 } else { 30 },
            vec![
                "CheckerHandler".into(),
                "ManagerHelper".into(),
                "ServiceWrapper".into(),
            ],
        );
        let (mut a, mut b, mut c, mut xcode) = (true, true, true, true);
        for s in std::iter::once(&self.rules).chain(local) {
            if let Some(x) = &s.max_file_lines {
                a = x.enabled.unwrap_or(a);
                lines = x.max_lines.unwrap_or(lines)
            }
            if let Some(x) = &s.max_identifier_length {
                b = x.enabled.unwrap_or(b);
                length = x.max_length.unwrap_or(length)
            }
            if let Some(x) = &s.banned_slop_suffixes {
                c = x.enabled.unwrap_or(c);
                if let Some(v) = &x.suffixes {
                    suffixes.clone_from(v)
                }
            }
            if let Some(x) = &s.xcode_settings {
                xcode = x.enabled.unwrap_or(xcode)
            }
            ensure!(lines > 0 && length >= 15 && suffixes.iter().all(|s| !s.is_empty()));
        }
        Ok(Params {
            lines: a.then_some(lines),
            length: b.then_some(length),
            suffixes: if c { suffixes } else { vec![] },
            xcode,
        })
    }
}
mod init;
pub use init::init;
pub use private_data::release_privacy;
trait Rule {
    fn run(&self, f: &File, p: &Params, out: &mut Vec<Value>) -> Result<()>;
}
fn warn(f: &File, id: &str, line: usize, column: usize, width: usize, msg: &str) -> Value {
    json!({"file":f.file,"line":line,"column":column,"end_line":line,"end_column":column+width,"source":"native","lane":"fast","rule_id":id,"original_severity":"warning","severity":"warning","promoted":false,"message":msg})
}
pub fn check(path: &Path, profile: Option<&str>, lane: &str) -> Result<(Value, i32)> {
    check_subset(path, profile, lane, None)
}
pub(crate) fn load(root: &Path) -> Result<Config> {
    let cfg = root.join("agent-rails.toml");
    let c: Config = if cfg.try_exists()? {
        toml::from_str(&fs::read_to_string(cfg)?)?
    } else {
        Config::default()
    };
    for lang in LANGS {
        c.params(lang)?;
    }
    ensure!(
        c.languages
            .as_ref()
            .is_none_or(|v| v.iter().all(|l| LANGS.contains(&l.as_str())))
    );
    ensure!(matches!(
        c.profile.as_deref(),
        None | Some("default" | "strict")
    ));
    ensure!(c.linters.keys().all(|n| matches!(
        n.as_str(),
        "swiftlint" | "biome" | "markuplint" | "swiftc" | "xcodebuild"
    )));
    c.validate()?;
    c.xcodebuild.validate()?;
    Ok(c)
}
pub(crate) fn check_subset(
    path: &Path,
    profile: Option<&str>,
    lane: &str,
    subset: Option<&BTreeSet<String>>,
) -> Result<(Value, i32)> {
    let (root, key) = if path.is_file() {
        locate(path)?
    } else {
        (path.canonicalize()?, String::new())
    };
    let c = load(&root)?;
    let selected = profile.or(c.profile.as_deref()).unwrap_or("default");
    ensure!(matches!(selected, "default" | "strict"));
    let mut idx = cache::selected(&root, &key)?;
    let mut ds = vec![];
    let coverage = if lane != "deep" {
        review::run(&root, &idx, &key, subset, &c, &mut ds)?
    } else {
        Coverage {
            privacy: private_data::patterns(&root, &c)?,
            ..Coverage::default()
        }
    };
    if let Some(files) = subset {
        idx.files.retain(|k, _| files.contains(k));
    }
    ensure!(key.is_empty() || idx.files.contains_key(&key) || idx.unsupported.contains_key(&key));
    let registry: [&dyn Rule; 4] = [
        &max_file_lines::Check,
        &max_identifier_length::Check,
        &banned_slop_suffixes::Check,
        &xcode_settings::Check,
    ];
    for f in idx.files.values() {
        if (!key.is_empty() && key != f.file)
            || c.languages
                .as_ref()
                .is_some_and(|v| !v.contains(&f.language))
        {
            continue;
        }
        let p = c.params(&f.language)?;
        if lane != "deep" {
            for rule in registry {
                rule.run(f, &p, &mut ds)?
            }
        }
    }
    if lane == "all" {
        std::thread::scope(|scope| -> Result<()> {
            let deep = scope.spawn(|| {
                let mut results = vec![];
                adapters::run(&root, &idx, &key, &c, "deep", &mut results)?;
                Ok::<_, anyhow::Error>(results)
            });
            adapters::run(&root, &idx, &key, &c, "fast", &mut ds)?;
            ds.extend(
                deep.join()
                    .map_err(|_| anyhow::anyhow!("deep job failed"))??,
            );
            Ok(())
        })?
    } else {
        adapters::run(&root, &idx, &key, &c, lane, &mut ds)?;
    }
    if lane != "deep" {
        html_accessibility::run(&root, &idx, &key, &c, &mut ds)?;
    }
    coverage.redact(&mut ds);
    let mut unsupported = json!(idx.unsupported_report());
    let mut partial = json!(coverage.partial);
    if let Some(re) = &coverage.privacy {
        private_data::redact(&mut unsupported, re);
        private_data::redact(&mut partial, re);
    }
    for d in &mut ds {
        if selected == "strict" && d["source"] == "native" && d["severity"] == "warning" {
            d["severity"] = json!("error");
            d["promoted"] = json!(true)
        }
    }
    ds.sort_by_cached_key(|d| {
        (
            d["file"].to_string(),
            d["line"].as_u64(),
            d["column"].as_u64(),
            d.to_string(),
        )
    });
    ds.dedup_by(|a, b| a["source"] == "native" && a == b);
    let status = i32::from(ds.iter().any(|d| d["severity"] == "error"));
    Ok((
        json!({"diagnostics":ds,"partial":partial,"unsupported":unsupported}),
        status,
    ))
}
mod astro_alt;
mod astro_client_only;
mod astro_html;
mod ci_failures;
mod comments;
mod debug_output;
mod dependency_changes;
mod fixme_comments;
mod hardcoded_secrets;
mod insecure_patterns;
mod lint_settings;
mod next_alt;
mod next_async_client;
mod next_image;
mod out_of_scope;
mod react_hooks;
mod react_keys;
mod react_labels;
mod stubs;
mod suppressions;
mod swallowed_errors;
mod swiftui_accessibility;
mod test_tampering;
mod todo_comments;
mod undeclared_dependencies;
