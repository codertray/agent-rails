use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.changed && (paths::lock(i.path()) || paths::manifest(i.path())) {
        out.line(1, "Review the changed dependency manifest or lockfile.");
    }
    Ok(())
}
