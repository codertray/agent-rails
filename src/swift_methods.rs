use tree_sitter::Node;

// Swift base names from the application and navigation delegate protocols.
// Multi-part selectors beginning with application or webView are already
// shorter than the minimum configurable identifier limit.
fn delegate_name(name: &str) -> bool {
    matches!(
        name,
        "applicationDidBecomeActive"
            | "applicationDidChangeOcclusionState"
            | "applicationDidChangeScreenParameters"
            | "applicationDidEnterBackground"
            | "applicationDidFinishLaunching"
            | "applicationDidHide"
            | "applicationDidReceiveMemoryWarning"
            | "applicationDidResignActive"
            | "applicationDidUnhide"
            | "applicationDidUpdate"
            | "applicationDockMenu"
            | "applicationOpenUntitledFile"
            | "applicationProtectedDataDidBecomeAvailable"
            | "applicationProtectedDataWillBecomeUnavailable"
            | "applicationShouldAutomaticallyLocalizeKeyCommands"
            | "applicationShouldAutomaticallyLocalizeKeyEquivalents"
            | "applicationShouldHandleReopen"
            | "applicationShouldOpenUntitledFile"
            | "applicationShouldRequestHealthAuthorization"
            | "applicationShouldTerminate"
            | "applicationShouldTerminateAfterLastWindowClosed"
            | "applicationSignificantTimeChange"
            | "applicationSupportsSecureRestorableState"
            | "applicationWillBecomeActive"
            | "applicationWillEnterForeground"
            | "applicationWillFinishLaunching"
            | "applicationWillHide"
            | "applicationWillResignActive"
            | "applicationWillTerminate"
            | "applicationWillUnhide"
            | "applicationWillUpdate"
            | "webViewWebContentProcessDidTerminate"
    )
}

fn has_modifier(node: Node, source: &str, wanted: &str) -> bool {
    node.named_children(&mut node.walk())
        .any(|child| match child.kind() {
            "modifiers" => has_modifier(child, source, wanted),
            "attribute" => source[child.byte_range()].split('(').next() == Some(wanted),
            "member_modifier" | "inheritance_modifier" | "function_modifier" => {
                &source[child.byte_range()] == wanted
            }
            _ => false,
        })
}

fn objc_delegate(function: Node, source: &str) -> bool {
    let Some(owner) = function.parent().and_then(|body| body.parent()) else {
        return false;
    };
    if !matches!(owner.kind(), "class_declaration" | "protocol_declaration") {
        return false;
    }
    let objc_protocol =
        owner.kind() == "protocol_declaration" && has_modifier(owner, source, "@objc");
    if !objc_protocol && !has_modifier(function, source, "@objc") {
        return false;
    }
    owner.named_children(&mut owner.walk()).any(|child| {
        (child.kind() == "inheritance_specifier"
            || (owner.kind() == "protocol_declaration"
                && Some(child) == owner.child_by_field_name("name")))
            && source[child.byte_range()].trim().ends_with("Delegate")
    })
}

pub(super) fn required(id: Node, name: &str, source: &str) -> bool {
    let Some(function) = id.parent() else {
        return false;
    };
    if !matches!(
        function.kind(),
        "function_declaration" | "protocol_function_declaration"
    ) {
        return false;
    }
    delegate_name(name.trim_matches('`'))
        || has_modifier(function, source, "override")
        || objc_delegate(function, source)
}
