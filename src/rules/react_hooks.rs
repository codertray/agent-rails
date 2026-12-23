use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if !matches!(i.file.language.as_str(), "javascript" | "typescript") {
        return Ok(());
    }
    for &n in &i.nodes {
        if n.kind() != "call_expression"
            || !n
                .child_by_field_name("function")
                .is_some_and(|x| pattern!(r"^(?:React\.)?use[A-Z0-9]").is_match(i.text(x)))
        {
            continue;
        }
        let mut child = n;
        while let Some(parent) = child.parent() {
            if matches!(parent.kind(), "if_statement" | "ternary_expression")
                && parent.child_by_field_name("condition") == Some(child)
            {
                child = parent;
                continue;
            }
            match parent.kind() {
                "function_expression"
                | "function_declaration"
                | "arrow_function"
                | "method_definition" => break,
                "if_statement" | "ternary_expression" | "switch_case" | "switch_default"
                | "for_statement" | "for_in_statement" | "while_statement" | "do_statement"
                | "catch_clause" | "try_statement" => {}
                "binary_expression"
                    if parent.child_by_field_name("right") == Some(child)
                        && parent
                            .child_by_field_name("operator")
                            .is_some_and(|x| matches!(i.text(x), "&&" | "||" | "??")) => {}
                _ => {
                    child = parent;
                    continue;
                }
            }
            out.node(n, "Call hooks at the top level in a stable order.");
            break;
        }
    }
    Ok(())
}
