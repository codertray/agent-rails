use super::*;
use regex::{Regex, RegexBuilder};
use std::process::Command;

fn names(root: &Path, terms: &[String], siblings: bool) -> Result<Regex> {
    let mut exact = terms.to_vec();
    exact.extend(
        [
            concat!("/Us", "ers/"),
            concat!("/var/", "folders"),
            concat!("/ho", "me/"),
        ]
        .map(String::from),
    );
    for dir in [
        std::env::home_dir(),
        Some(root.into()),
        root.parent().map(PathBuf::from),
    ]
    .into_iter()
    .flatten()
    {
        if dir.components().count() > 2 {
            exact.push(dir.to_string_lossy().into_owned())
        }
    }
    if let Ok(value) = std::env::var("AGENT_RAILS_PRIVATE_TERMS") {
        exact.extend(value.lines().map(String::from))
    }
    if root.ancestors().any(|p| p.join(".git").exists()) {
        let git_path = history::output(
            root,
            &["rev-parse", "--git-path", "info/agent-rails-private"],
        )?;
        let private = root.join(git_path.trim_end());
        if private.try_exists()? {
            exact.extend(fs::read_to_string(private)?.lines().map(String::from))
        }
    }
    for (command, args) in [
        ("hostname", vec![]),
        ("/usr/sbin/scutil", vec!["--get", "ComputerName"]),
        ("/usr/sbin/scutil", vec!["--get", "LocalHostName"]),
    ] {
        if let Ok(out) = Command::new(command).args(args).output()
            && out.status.success()
        {
            let name = String::from_utf8(out.stdout)?.trim().to_string();
            if let Some(short) = name.strip_suffix(".local") {
                exact.push(short.to_string());
            }
            exact.push(name);
        }
    }
    let mut parts: Vec<_> = exact
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(regex::escape)
        .collect();
    if siblings {
        sibling_folders::add(root, &mut parts)?
    }
    Ok(RegexBuilder::new(&parts.join("|"))
        .case_insensitive(true)
        .build()?)
}
pub(crate) fn patterns(root: &Path, c: &Config) -> Result<Option<Regex>> {
    let privacy = c.rules.private_data.as_ref();
    let siblings = c
        .rules
        .sibling_folders
        .as_ref()
        .and_then(|s| s.enabled)
        .unwrap_or(false);
    if !privacy.and_then(|p| p.enabled).unwrap_or(siblings) {
        return Ok(None);
    }
    Ok(Some(names(
        root,
        privacy.and_then(|o| o.terms.as_deref()).unwrap_or_default(),
        siblings,
    )?))
}
fn matches(re: &Regex, text: &str) -> bool {
    re.is_match(&text.replace('\\', "/"))
}
pub(super) fn check(
    re: &Regex,
    path: &str,
    content: &str,
    staged: Option<&str>,
    out: &mut Findings,
) {
    if matches(re, path) {
        out.line(1, "Private reference in a file name.");
    }
    let mut lines = BTreeSet::new();
    for data in std::iter::once(content).chain(staged) {
        for (line, text) in data.lines().enumerate() {
            if path == "agent-rails.toml"
                && text.trim_start().starts_with("terms")
                && text.contains('=')
            {
                continue;
            }
            if matches(re, text) {
                lines.insert(line + 1);
            }
        }
    }
    for line in lines {
        out.line(line, "Remove a local path or private reference.");
    }
}

// The standalone release guard always checks tracked files and both Git snapshots.
pub fn release_privacy(root: &Path, siblings: bool) -> Result<i32> {
    let path = history::output(root, &["rev-parse", "--show-toplevel"])?;
    let root = Path::new(path.trim_end());
    let re = names(root, &[], siblings)?;
    let files = history::History::read(root, true)?;
    let mut failed = false;
    for (file, staged) in files.staged {
        let path = root.join(&file);
        let working = if path.is_symlink() {
            fs::read_link(path)?.to_string_lossy().into_owned()
        } else if path.try_exists()? {
            String::from_utf8_lossy(&fs::read(path)?).into_owned()
        } else {
            String::new()
        };
        let hidden = matches(&re, &file);
        if hidden || matches(&re, &staged) || matches(&re, &working) {
            let label = if hidden { "[redacted filename]" } else { &file };
            eprintln!("Private reference in {label:?}");
            failed = true;
        }
    }
    Ok(i32::from(failed))
}

pub(crate) fn redact(value: &mut Value, re: &Regex) {
    match value {
        Value::Object(map) => {
            for (k, mut item) in std::mem::take(map) {
                redact(&mut item, re);
                let name = if matches(re, &k) {
                    "[redacted]".into()
                } else {
                    k
                };
                map.insert(name, item);
            }
        }
        Value::Array(items) => {
            for item in items {
                redact(item, re);
            }
        }
        Value::String(text) if matches(re, text) => *text = "[redacted]".into(),
        _ => {}
    }
}
