use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if !paths::ci(i.path()) || !i.changed {
        return Ok(());
    }
    for (line, s) in i.lines() {
        let bypass = pattern!(
            r"(?i)\b(?:continue-on-error|allow_failure)\s*:\s*true\b|\|\|\s*true\b|--passWithNoTests\b"
        );
        if i.added.contains(&line) && bypass.is_match(s.split('#').next().unwrap_or_default()) {
            out.line(
                line,
                "CI can now report success despite checks failing or tests missing.",
            );
        }
    }
    Ok(())
}
