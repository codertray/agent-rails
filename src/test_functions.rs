use tree_sitter::Node;

fn test_name(name: &str) -> bool {
    let name = name.trim_matches('`').trim_start_matches('_');
    name.ends_with("_test")
        || ["test", "Test"].iter().any(|prefix| {
            name.strip_prefix(prefix).is_some_and(|tail| {
                tail.starts_with('_')
                    || tail
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit())
            })
        })
}

fn marker(n: Node, source: &str) -> bool {
    match n.kind() {
        "modifiers" => n.named_children(&mut n.walk()).any(|c| marker(c, source)),
        "attribute" | "attribute_item" | "decorator" => {
            let path = source[n.byte_range()]
                .trim_start_matches('@')
                .trim_start_matches("#[")
                .split(['(', ']'])
                .next()
                .unwrap_or_default()
                .trim();
            matches!(
                path.rsplit(['.', ':']).next(),
                Some("Test" | "test" | "rstest" | "test_case")
            )
        }
        _ => false,
    }
}

pub(super) fn is_test(id: Node, name: &str, source: &str) -> bool {
    let Some(function) = id.parent() else {
        return false;
    };
    match function.kind() {
        "function_declaration" | "function_item" | "method_declaration" | "method_definition" => {}
        "variable_declarator"
            if function
                .child_by_field_name("value")
                .is_some_and(|v| matches!(v.kind(), "arrow_function" | "function_expression")) => {}
        _ => return false,
    }
    if test_name(name)
        || function
            .named_children(&mut function.walk())
            .any(|c| marker(c, source))
    {
        return true;
    }
    // Rust attributes and TypeScript decorators can be siblings of the declaration.
    let mut prev = function.prev_named_sibling();
    while let Some(node) = prev {
        match node.kind() {
            "attribute_item" | "decorator" if marker(node, source) => return true,
            "attribute_item" | "decorator" | "line_comment" | "block_comment" | "comment" => {
                prev = node.prev_named_sibling()
            }
            _ => break,
        }
    }
    false
}
