use super::*;

fn labeled(s: &str) -> bool {
    pattern!(
        r"\.accessibilityLabel\s*\(|\.accessibilityHidden\s*\(\s*true\s*\)|\blabel:\s*Text\s*\("
    )
    .is_match(s)
}
fn chain(mut n: Node) -> Node {
    while let Some(p) = n
        .parent()
        .filter(|x| matches!(x.kind(), "navigation_expression" | "call_expression"))
    {
        n = p;
    }
    n
}
fn image(i: &Input, n: Node, out: &mut Findings) {
    let decorative = pattern!(r"Image\s*\(\s*decorative:");
    if labeled(i.text(chain(n))) || decorative.is_match(i.text(n)) {
        return;
    }
    let button = std::iter::successors(n.parent(), |x| x.parent()).find(|p| {
        p.kind() == "call_expression"
            && p.named_child(0)
                .is_some_and(|x| matches!(i.text(x), "Button" | "SwiftUI.Button"))
    });
    if let Some(b) = button {
        let body = i.text(chain(b));
        let title = pattern!(r#"\b(?:Text|Label)\s*\(|Button\s*\(\s*""#);
        if !labeled(body) && !title.is_match(body) {
            out.node(b, "Give this icon-only button an accessible name.");
        }
    } else {
        out.node(
            n,
            "Provide an image label or explicitly mark it decorative.",
        );
    }
}
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.file.language != "swift" {
        return Ok(());
    }
    let control = pattern!(
        r"^(?:SwiftUI\.)?(?:Button|Link|NavigationLink|Toggle|Picker|Slider|TextField|SecureField|Stepper|Menu)\s*[({]"
    );
    for &n in &i.nodes {
        if n.kind() != "call_expression" {
            continue;
        }
        let Some(callee) = n.named_child(0) else {
            continue;
        };
        let target = i.text(callee);
        match target {
            "Image" | "SwiftUI.Image" => image(i, n, out),
            _ if target.ends_with(".onTapGesture") && !control.is_match(target) => {
                out.node(
                    callee,
                    "Prefer a semantic control over a tap gesture on a non-control.",
                );
            }
            _ => {}
        }
    }
    Ok(())
}
