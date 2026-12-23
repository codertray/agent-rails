use super::*;
fn weak_hash(i: &Input, n: Node, name: &str) -> bool {
    let hash = pattern!(
        r"(?i)^(?:[a-z0-9_]+[.:]+)*(?:md5|sha_?1|createhash)(?:[.:]+(?:new|digest|compute))?$"
    );
    if !hash.is_match(name) {
        return false;
    }
    if name.to_ascii_lowercase().ends_with("createhash")
        && !pattern!(r#"(?i)createhash\(\s*['"](?:md5|sha1)['"]"#).is_match(i.text(n))
    {
        return false;
    }
    let mut context = n;
    while let Some(parent) = context.parent() {
        if matches!(
            parent.kind(),
            "statement_block" | "block" | "program" | "source_file" | "statements"
        ) {
            break;
        }
        context = parent;
    }
    pattern!(r"(?i)password|passwd|credential|auth|token|signature|secret")
        .is_match(i.text(context))
}
fn tls_disabled(text: &str) -> bool {
    pattern!(r#"(?i)^(?:[\w.]+\.)?["']?(?:(?:rejectUnauthorized|verify_ssl|verify|checkServerIdentity)["']?\s*[:=]\s*false|(?:InsecureSkipVerify|danger_accept_invalid_certs)["']?\s*[:=]\s*true)$"#).is_match(text)
}
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    let ats = pattern!(
        r"(?s)<key>\s*NSAllows(?:ArbitraryLoads|ArbitraryLoadsInWebContent|ArbitraryLoadsForMedia|InsecureHTTPLoads)\s*</key>\s*<true\s*/>"
    );
    if i.path().ends_with(".plist") {
        for m in ats.find_iter(i.source) {
            out.line(
                i.source[..m.start()].matches('\n').count() + 1,
                "Remove the transport security exception.",
            );
        }
    }
    let sink = pattern!(
        r"(?i)(?:^|[.:])(?:query|queryrow|execute|exec|execsync|system|raw|popen|command|shell|run_query)$"
    );
    let joined = pattern!(
        r#"(?s)["'`].*?(?:["']\s*\+|\$\{|\\\()|\+\s*["']|\.join\s*\(|(?:Sprintf|format!)\("#
    );
    for &n in &i.nodes {
        match n.kind() {
            "call_expression" | "new_expression" => {
                let Some(target) = n
                    .child_by_field_name("function")
                    .or_else(|| n.named_child(0))
                else {
                    continue;
                };
                let name = i.text(target);
                let args = &i.source[target.end_byte()..n.end_byte()];
                if sink.is_match(name) && joined.is_match(args) {
                    out.node(
                        n,
                        "Use bound query parameters or separate command arguments.",
                    );
                }
                if weak_hash(i, n, name) {
                    out.node(
                        n,
                        "Replace a weak security hash with a suitable modern mechanism.",
                    );
                }
            }
            "pair"
            | "keyed_element"
            | "assignment_expression"
            | "assignment"
            | "field_initializer"
            | "value_argument"
                if tls_disabled(i.text(n)) =>
            {
                out.node(n, "Keep certificate verification enabled.");
            }
            _ => {}
        }
    }
    Ok(())
}
