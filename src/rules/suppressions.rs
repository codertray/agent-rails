use super::*;
pub(super) fn marker(s: &str) -> bool {
    pattern!(r"(?i)\b(?:eslint-disable|biome-ignore|swiftlint:\s*disable|nolint|markuplint-disable|noqa|ts-(?:ignore|expect-error|nocheck))\b|#!?\[\s*allow\s*\(").is_match(s)
}
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.path().ends_with(".py") {
        for (line, s) in i.lines() {
            if i.added.contains(&line) && s.trim_start().starts_with('#') && marker(s) {
                out.line(line, "A new directive suppresses diagnostics.");
            }
        }
    }
    for n in i.nodes.iter().copied().filter(|n| {
        n.kind().ends_with("comment")
            || matches!(n.kind(), "attribute_item" | "inner_attribute_item")
    }) {
        if i.new_node(n) && marker(i.text(n)) {
            out.node(n, "A new directive suppresses diagnostics.");
        }
    }
    Ok(())
}
