use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    for &n in &i.nodes {
        let text = || i.text(n);
        let problem = match n.kind() {
            "catch_clause" | "catch_block" => {
                let body = n.child_by_field_name("body").or_else(|| {
                    n.named_children(&mut n.walk())
                        .find(|x| x.kind() == "statements")
                });
                body.is_none_or(|b|b.named_children(&mut b.walk()).filter(|x|!x.kind().ends_with("comment")).all(|x|{
let hidden=pattern!(r"^(?:return(?:\s+(?:null|nil|undefined|false))?|void\s+\w+|_\s*=\s*\w+|(?:console\.(?:log|debug)|print|debugPrint)\s*\([^;]*\))\s*;?$");
                    hidden.is_match(i.text(x).trim())
                }))
            }
            "try_operator" => text() == "try?",
            "short_var_declaration" | "assignment_statement" if i.file.language == "go" => {
                pattern!(r"(?s)(?:^|,)\s*_\s*:?=\s*[\w.]+\s*\(").is_match(text())
            }
            "if_statement" if i.file.language == "go" => pattern!(
                r"(?s)\b\w*[eE]rr\s*!=\s*nil\s*\{\s*return\s+(?:[^;{}]*,\s*)?nil\s*;?\s*\}"
            )
            .is_match(text()),
            "let_declaration" if i.file.language == "rust" => {
                n.child_by_field_name("pattern")
                    .is_some_and(|x| i.text(x) == "_")
                    && n.child_by_field_name("value")
                        .is_some_and(|x| matches!(x.kind(), "call_expression" | "await_expression"))
            }
            _ => false,
        };
        if problem {
            out.node(n, "Handle or propagate the error instead of discarding it.");
        }
    }
    Ok(())
}
