use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    for &n in &i.nodes {
        if !matches!(n.kind(), "jsx_opening_element" | "jsx_self_closing_element") {
            continue;
        }
        let text = i.text(n);
        let control = pattern!(r"^<(?:input|textarea|select)\b");
        let exempt = pattern!(
            r#"\saria-label(?:ledby)?\s*=|\stype\s*=\s*["'](?:hidden|submit|button|reset|image)["']|\{\.\.\."#
        );
        if !control.is_match(text) || exempt.is_match(text) {
            continue;
        }
        if std::iter::successors(n.parent(), |p| p.parent()).any(|p| {
            p.kind() == "jsx_element"
                && p.named_child(0)
                    .is_some_and(|o| i.text(o).starts_with("<label"))
        }) {
            continue;
        }
        if let Some(m) = pattern!(r#"\sid\s*=\s*("[^"]+"|'[^']+'|\{[^}]+\})"#).captures(text) {
            let id = m[1].trim_matches(['\'', '"']);
            if i.nodes.iter().any(|&o| {
                o.kind() == "jsx_opening_element"
                    && i.text(o).starts_with("<label")
                    && pattern!(r#"\shtmlFor\s*=\s*("[^"]+"|'[^']+'|\{[^}]+\})"#)
                        .captures(i.text(o))
                        .is_some_and(|a| a[1].trim_matches(['\'', '"']) == id)
            }) {
                continue;
            }
        }
        out.node(
            n,
            "Associate this form control with a visible or accessible label.",
        );
    }
    Ok(())
}
