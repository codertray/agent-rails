use super::*;
pub(super) fn project(i: &Input) -> bool {
    if !matches!(i.file.language.as_str(), "javascript" | "typescript") {
        return false;
    }
    if i.file.imports.iter().any(|m| m.starts_with("next/")) {
        return true;
    }
    if ["next.config.js", "next.config.mjs", "next.config.ts"]
        .iter()
        .any(|p| i.root.join(p).is_file())
    {
        return true;
    }
    undeclared_dependencies::find(i.root, i.path(), "package.json")
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|v| {
            !v["dependencies"]["next"].is_null() || !v["devDependencies"]["next"].is_null()
        })
}
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if project(i) {
        for &n in &i.nodes {
            if matches!(n.kind(), "jsx_opening_element" | "jsx_self_closing_element")
                && n.child_by_field_name("name")
                    .is_some_and(|x| i.text(x) == "img")
                && !n
                    .parent()
                    .is_some_and(|p| i.text(p).starts_with("<picture"))
            {
                out.node(
                    n,
                    "Consider the Next.js image component for optimized loading.",
                );
            }
        }
    }
    Ok(())
}
