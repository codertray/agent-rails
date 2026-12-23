use super::*;

pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if !next_image::project(i) {
        return Ok(());
    }
    let Some(root) = i.nodes.first() else {
        return Ok(());
    };
    let client = root
        .named_children(&mut root.walk())
        .filter(|n| n.kind() != "comment")
        .take_while(|n| n.kind() == "expression_statement")
        .any(|n| {
            matches!(
                i.text(n).trim_end_matches(';').trim(),
                r#""use client""# | "'use client'"
            )
        });
    if !client {
        return Ok(());
    }
    for &node in &i.nodes {
        if !matches!(
            node.kind(),
            "function_declaration" | "function_expression" | "arrow_function"
        ) || !i.text(node).starts_with("async ")
        {
            continue;
        }
        let owner = node.parent();
        let name = node
            .child_by_field_name("name")
            .or_else(|| owner.and_then(|p| p.child_by_field_name("name")));
        let component = name.is_some_and(|n| i.text(n).starts_with(char::is_uppercase));
        let default_export = owner.is_some_and(|p| {
            p.kind() == "export_statement" && i.text(p).starts_with("export default")
        });
        if component || default_export {
            out.node(
                node,
                "Keep client components synchronous or move asynchronous work to the server.",
            );
        }
    }
    Ok(())
}
