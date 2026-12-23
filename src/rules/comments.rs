use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, o: &Comments) -> Result<()> {
    let header = i
        .nodes
        .iter()
        .find(|n| n.child_count() == 0 && !n.kind().ends_with("comment"))
        .map_or(i.source.len(), |n| n.start_byte());
    let licensed = pattern!(r"(?i)copyright|SPDX-License-Identifier|\blicen[cs]e\b")
        .is_match(&i.source[..header]);
    for n in i.comments() {
        let s = i.text(n);
        if o.keep_license.unwrap_or(true) && licensed && n.start_byte() < header {
            continue;
        }
        if o.keep_docs.unwrap_or(true)
            && ["///", "//!", "/**", "/*!"]
                .iter()
                .any(|p| s.starts_with(p))
        {
            continue;
        }
        let directive = pattern!(
            r"^//\s*(?:go:|swift-tools-version:|swiftformat:|/\s*<reference|@ts-check|# sourceMappingURL)|^/\*\s*(?:eslint|global|@jsx)"
        );
        if o.keep_directives.unwrap_or(true) && (suppressions::marker(s) || directive.is_match(s)) {
            continue;
        }
        out.node(n, "Remove an unnecessary comment or clarify the code.");
    }
    Ok(())
}
