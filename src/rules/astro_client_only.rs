use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.file.language == "astro" {
        for &n in &i.nodes {
            if n.kind() == "attribute"
                && pattern!(r#"^client:only(?:\s*=\s*(?:""|'')\s*)?$"#).is_match(i.text(n))
            {
                out.node(
                    n,
                    "Provide the framework renderer hint for client-only hydration.",
                );
            }
        }
    }
    Ok(())
}
