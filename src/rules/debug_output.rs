use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if paths::test(i.path()) {
        return Ok(());
    }
    let tests: Vec<_> = i
        .nodes
        .iter()
        .copied()
        .filter(|n| {
            n.child_by_field_name("name")
                .is_some_and(|id| crate::test_functions::is_test(id, i.text(id), i.source))
                || (n.kind() == "call_expression"
                    && n.named_child(0)
                        .is_some_and(|id| matches!(i.text(id), "it" | "test" | "describe")))
        })
        .map(|n| n.byte_range())
        .collect();
    for &n in &i.nodes {
        if !matches!(
            n.kind(),
            "call_expression" | "macro_invocation" | "debugger_statement"
        ) {
            continue;
        }
        if tests.iter().any(|t| t.contains(&n.start_byte())) {
            continue;
        }
        let name = n.named_child(0).map(|x| i.text(x)).unwrap_or_default();
        if matches!(
            name,
            "print" | "NSLog" | "debugPrint" | "console.log" | "fmt.Println" | "println" | "dbg"
        ) || n.kind() == "debugger_statement"
        {
            out.node(
                n,
                "Remove debug output or route it through structured logging.",
            );
        }
    }
    Ok(())
}
