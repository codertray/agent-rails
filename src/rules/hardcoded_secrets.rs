use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, o: &Secrets) -> Result<()> {
    let name = paths::base(i.path());
    if i.tracked
        && (name == ".env" || name.starts_with(".env."))
        && ![".example", ".sample", ".template", ".dist"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
    {
        out.line(1, "Keep environment files out of version control.");
    }
    let token = pattern!(
        r"\b(?:AKIA[A-Z0-9]{16}|gh[pousr]_[a-zA-Z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|sk-(?:proj-)?[A-Za-z0-9_-]{20,}|xox[baprs]-[a-zA-Z0-9-]{16,}|sk_live_[A-Za-z0-9]{16,})\b|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----"
    );
    let assigned = pattern!(
        r#"(?i)(?:^|[,{;])\s*(?:(?:const|var|let|export|public|private|static|final|String)\s+)*["']?(?:api[_-]?key|secret|password|access[_-]?token|auth[_-]?token|client[_-]?secret|token|secret[_-]?key)["']?\s*[:=]\s*["'`]([^"'\s`]+)["'`]"#
    );
    // A generic name/value pair inside a string is an example, not an
    // assignment. Provider-specific tokens are still checked in all text.
    let examples: Vec<_> = if i.path().ends_with(".py") {
        pattern!(r#"(?s)""".*?"""|\x27{3}.*?\x27{3}|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'"#)
            .find_iter(i.source)
            .map(|m| m.range())
            .collect()
    } else {
        Vec::new()
    };
    let mut offset = 0;
    let mut lines = BTreeSet::new();
    for (idx, s) in i.source.split_inclusive('\n').enumerate() {
        if token.is_match(s)
            || assigned.captures_iter(s).any(|m| {
                let start = offset + m.get(0).unwrap().start();
                let prior = examples.partition_point(|r| r.start < start);
                if prior > 0 && examples[prior - 1].contains(&start) {
                    return false;
                }
                let v = &m[1];
                v.len() >= o.min_length.unwrap_or(12)
                    && !v.starts_with('$')
                    && !v.starts_with('<')
                    && !v.contains("process.env")
                    && !v.to_ascii_lowercase().starts_with("your_")
            })
        {
            lines.insert(idx + 1);
        }
        offset += s.len();
    }
    for line in lines {
        out.line(
            line,
            "Remove the embedded credential and rotate it if exposed.",
        );
    }
    Ok(())
}
