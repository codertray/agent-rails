use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if next_image::project(i) {
        for &n in &i.nodes {
            if matches!(n.kind(), "jsx_opening_element" | "jsx_self_closing_element")
                && n.child_by_field_name("name")
                    .is_some_and(|x| matches!(i.text(x), "Image" | "img"))
                && !pattern!(r"\salt\s*=|\{\.\.\.").is_match(i.text(n))
            {
                out.node(
                    n,
                    "Provide an image alternative or an empty alt for decoration.",
                );
            }
        }
    }
    Ok(())
}
