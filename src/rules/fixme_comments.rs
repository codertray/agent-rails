use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    for n in i.comments() {
        if pattern!(r"(?i)\bfixme\b").is_match(i.text(n)) {
            out.node(n, "Resolve the fixme comment.");
        }
    }
    Ok(())
}
