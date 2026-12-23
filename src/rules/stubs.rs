use super::*;

pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    let fatal = pattern!(r#"(?i)^fatalError\s*\(\s*"\s*(?:not implemented|todo|unimplemented)"#);
    let placeholder = pattern!(
        r#"(?is)^\{?\s*(?:return\s+)?(?:null|undefined|nil|None|["'](?:placeholder|not implemented|todo)["'])\s*;?\s*\}?$"#
    );
    for &n in &i.nodes {
        let stub = match n.kind() {
            "macro_invocation" => pattern!(r"^(?:todo|unimplemented)!\s*\(").is_match(i.text(n)),
            "call_expression" if i.file.language == "swift" => fatal.is_match(i.text(n)),
            "function_declaration"
            | "function_item"
            | "function_expression"
            | "method_definition"
            | "method_declaration"
            | "arrow_function" => n
                .child_by_field_name("body")
                .is_some_and(|body| placeholder.is_match(i.text(body))),
            _ => false,
        };
        if stub {
            out.node(n, "Replace the placeholder with an implementation.");
        }
    }
    Ok(())
}
