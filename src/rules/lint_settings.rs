use super::*;

fn relaxed(text: &str) -> Vec<(usize, String)> {
    let weak = pattern!(r#"(?i)([\w./@-]+)["']?\s*[:=]\s*(false|true|["']off["']|0\b)"#);
    let mut matches = vec![];
    for (idx, line) in text.lines().enumerate() {
        let s = line.trim_start();
        if s.starts_with(['#', '/']) {
            continue;
        }
        if s.starts_with("disabled_rules:") {
            matches.push((idx + 1, "disabled_rules".into()))
        }
        for m in weak.captures_iter(s) {
            let name = m[1].to_ascii_lowercase();
            let value = m[2].to_ascii_lowercase();
            let relaxed = match value.as_str() {
                "false" => {
                    ["strict", "noimplicit", "nounused", "nounchecked"]
                        .iter()
                        .any(|p| name.starts_with(p))
                        || matches!(
                            name.as_str(),
                            "enabled" | "checkjs" | "recommended" | "exactoptionalpropertytypes"
                        )
                }
                "true" => {
                    name.starts_with("suppress")
                        || matches!(name.as_str(), "skiplibcheck" | "allowjs")
                }
                _ => true,
            };
            if relaxed {
                matches.push((idx + 1, name))
            }
        }
    }
    matches
}
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if !i.changed || !paths::lint(i.path()) {
        return Ok(());
    }
    let strict = pattern!(
        r#"(?i)\b(strict\w*|noImplicit\w+|checkJs|noUnused\w+|noUncheckedIndexedAccess)["']?\s*:\s*true\b"#
    );
    let checks = |s: &str| {
        strict
            .captures_iter(s)
            .map(|m| m[1].to_string())
            .collect::<BTreeSet<_>>()
    };
    let retained = checks(i.source);
    if checks(i.old)
        .difference(&retained)
        .any(|name| !i.source.contains(name))
    {
        out.line(1, "A strict type-checking option was removed.");
    }
    let levels = pattern!(r#"([\w./@-]+)["']?\s*:\s*["'](warn|error)["']"#);
    let errors: BTreeSet<_> = levels
        .captures_iter(i.old)
        .filter(|m| &m[2] == "error")
        .map(|m| m[1].to_owned())
        .collect();
    let mut before = relaxed(i.old);
    let mut reported = BTreeSet::new();
    for (line, setting) in relaxed(i.source) {
        if let Some(pos) = before.iter().position(|(_, s)| s == &setting) {
            before.swap_remove(pos);
        } else if reported.insert(line) {
            out.line(line, "A lint or type-checking setting was relaxed.");
        }
    }
    for (line, text) in i.lines() {
        if i.added.contains(&line)
            && levels
                .captures_iter(text)
                .any(|m| &m[2] == "warn" && errors.contains(&m[1]))
            && reported.insert(line)
        {
            out.line(line, "A lint error was downgraded to a warning.");
        }
    }
    Ok(())
}
