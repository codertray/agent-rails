use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, o: &ScopePaths) -> Result<()> {
    if !i.changed || (i.path() == "agent-rails.toml" && !i.tracked && i.old.is_empty()) {
        return Ok(());
    }
    let path = i.path();
    if o.allowed_paths.as_ref().is_some_and(|paths| {
        !paths.is_empty()
            && !paths
                .iter()
                .any(|prefix| Path::new(path).starts_with(prefix.trim_start_matches("./")))
    }) {
        out.line(1, "This change is outside the allowed paths.");
    }
    if paths::lock(path) || paths::lint(path) || paths::ci(path) {
        out.line(1, "Review this change to a protected project file.");
    }
    Ok(())
}
