use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.file.language == "astro" {
        for &n in &i.nodes {
            if n.kind() == "attribute" && pattern!(r"^set:html\s*=\s*\{").is_match(i.text(n)) {
                out.node(
                    n,
                    "Review unescaped HTML. Prefer escaped text for dynamic content.",
                );
            }
        }
    }
    Ok(())
}
