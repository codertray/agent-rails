use super::*;

pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    for &node in &i.nodes {
        if node.kind() != "call_expression"
            || !node
                .child_by_field_name("function")
                .is_some_and(|f| i.text(f).ends_with(".map"))
        {
            continue;
        }
        let Some(callback) = node
            .child_by_field_name("arguments")
            .and_then(|a| a.named_child(0))
        else {
            continue;
        };
        let Some(mut element) = callback.child_by_field_name("body") else {
            continue;
        };
        if element.kind() == "statement_block" {
            let Some(ret) = element
                .named_children(&mut element.walk())
                .find(|n| n.kind() == "return_statement")
                .and_then(|n| n.named_child(0))
            else {
                continue;
            };
            element = ret;
        }
        while element.kind() == "parenthesized_expression" {
            let Some(child) = element.named_child(0) else {
                break;
            };
            element = child;
        }
        let tag = match element.kind() {
            "jsx_element" => element.named_child(0).unwrap_or(element),
            "jsx_self_closing_element" => element,
            _ => continue,
        };
        if !tag.named_children(&mut tag.walk()).any(|a| {
            a.kind() == "jsx_expression"
                || a.kind() == "jsx_attribute"
                    && a.named_child(0).is_some_and(|n| i.text(n) == "key")
        }) {
            out.node(
                tag,
                "Give each element returned from a list mapping a stable key.",
            );
        }
    }
    Ok(())
}
