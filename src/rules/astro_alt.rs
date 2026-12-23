use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.file.language == "astro" {
        for &n in &i.nodes {
            if matches!(n.kind(), "start_tag" | "self_closing_tag")
                && pattern!(r"^<(?:img|Image|Picture)\b").is_match(i.text(n))
                && !pattern!(r"\salt\s*=|\{\.\.\.|\{alt\}").is_match(i.text(n))
            {
                out.node(
                    n,
                    "Provide alt text or an empty alt for a decorative image.",
                );
            }
        }
    }
    Ok(())
}
