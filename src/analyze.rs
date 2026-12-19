use super::*;
fn literal(n: Node, s: &str) -> String {
    s[n.byte_range()].into()
}
fn first_id(mut n: Node) -> Option<Node> {
    loop {
        if n.kind().ends_with("identifier") {
            return Some(n);
        }
        n = n.named_child(0)?
    }
}
pub(super) fn visit(n: Node, s: &str, f: &mut File, scopes: &mut Vec<Scope>, decl: Option<usize>) {
    let k = n.kind();
    let line = n.start_position().row + 1;
    let end_line = n.end_position().row + 1;
    let col = n.start_position().column + 1;
    f.nodes += 1;
    f.errors += usize::from(n.is_error() || n.is_missing());
    let declaration = k.ends_with("_declaration")
        || k.ends_with("_item")
        || k.ends_with("_spec")
        || matches!(
            k,
            "short_var_declaration"
                | "variable_declarator"
                | "method_definition"
                | "property_signature"
                | "parameter"
                | "enum_variant"
                | "function_signature"
        );
    let id = if declaration {
        n.child_by_field_name("name")
            .or_else(|| n.child_by_field_name("pattern"))
            .or_else(|| {
                (k == "short_var_declaration")
                    .then(|| n.child_by_field_name("left"))
                    .flatten()
            })
            .and_then(first_id)
    } else {
        None
    };
    let decl = id.map(|x| x.id()).or(decl);
    if k == "attribute_value" || k == "string_fragment" {
        let parent = n.parent();
        let outer = parent.and_then(|p| p.parent());
        let attribute = if k == "attribute_value" {
            parent
                .filter(|p| p.kind() == "attribute")
                .or(outer)
                .and_then(|p| p.named_child(0))
                .map(|x| literal(x, s))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let method = outer
            .and_then(|x| x.parent())
            .filter(|x| x.kind() == "call_expression")
            .and_then(|x| x.named_child(0))
            .map(|x| literal(x, s))
            .unwrap_or_default();
        let method = method.rsplit('.').next().unwrap();
        let plain = matches!(attribute.as_str(), "id" | "class")
            || matches!(
                method,
                "getElementById" | "getElementsByClassName" | "getElementsByTagName"
            );
        if plain
            || matches!(
                method,
                "querySelector" | "querySelectorAll" | "closest" | "matches" | "$"
            )
        {
            static TOKENS: std::sync::LazyLock<regex::Regex> =
                std::sync::LazyLock::new(|| regex::Regex::new(r"[\w-]+").unwrap());
            let raw = &s[n.byte_range()];
            for token in TOKENS.find_iter(raw) {
                let prefix = &raw[..token.start()];
                let offset = prefix.matches('\n').count();
                f.symbols.push(Symbol {
                    name: token.as_str().into(),
                    line: line + offset,
                    column: if offset == 0 {
                        col + prefix.len()
                    } else {
                        prefix.rsplit('\n').next().unwrap().len() + 1
                    },
                    term: true,
                    definition: false,
                    test_function: false,
                    framework_method: false,
                });
            }
        }
    }
    if k.ends_with("identifier") || k == "tag_name" {
        let name = literal(n, s);
        if decl == Some(n.id()) || n.parent().is_some_and(|p| p.kind() == "export_specifier") {
            let mut ancestor = n.parent();
            while let Some(parent) = ancestor {
                if parent.kind() == "export_statement"
                    || parent.child_by_field_name("visibility").is_some()
                    || parent
                        .named_child(0)
                        .is_some_and(|x| x.kind() == "visibility_modifier")
                {
                    f.exports.insert(name.clone());
                    break;
                }
                if matches!(
                    parent.kind(),
                    "block"
                        | "statement_block"
                        | "class_body"
                        | "function_body"
                        | "object"
                        | "arguments"
                ) {
                    break;
                }
                ancestor = parent.parent();
            }
        }
        f.symbols.push(Symbol {
            framework_method: decl == Some(n.id())
                && f.language == "swift"
                && swift_methods::required(n, &name, s),
            test_function: decl == Some(n.id()) && test_functions::is_test(n, &name, s),
            name,
            line,
            column: col,
            definition: decl == Some(n.id()),
            term: k == "tag_name",
        });
    }
    if k == "mod_item"
        && n.child_by_field_name("body").is_none()
        && let Some(name) = id
    {
        f.imports.insert(literal(name, s));
    }
    if matches!(
        k,
        "import_statement"
            | "export_statement"
            | "import_spec"
            | "import_declaration"
            | "use_declaration"
    ) {
        let raw = &s[n.byte_range()];
        let module = n
            .child_by_field_name("source")
            .or_else(|| n.child_by_field_name("path"))
            .map(|x| literal(x, s))
            .or_else(|| match (k, f.language.as_str()) {
                ("use_declaration", "rust") => raw
                    .split_whitespace()
                    .skip_while(|w| *w != "use")
                    .nth(1)
                    .and_then(|path| {
                        path.split("::")
                            .find(|x| !matches!(*x, "crate" | "self" | "super"))
                    })
                    .map(String::from),
                ("import_declaration", "swift") => raw.split_whitespace().nth(1).map(String::from),
                _ => None,
            });
        if let Some(m) = module {
            f.imports
                .insert(m.trim_matches(['\'', '"', ';']).to_owned());
        }
    }
    if matches!(
        k,
        "call_expression" | "navigation_expression" | "member_expression"
    ) && end_line > line
        && let Some(base) = n.named_child(0).and_then(first_id)
    {
        f.chains.push(Chain {
            name: literal(base, s),
            line,
            end_line,
        })
    }
    let tag = if matches!(k, "element" | "script_element" | "style_element") {
        n.named_child(0)
            .and_then(|x| x.named_child(0))
            .filter(|x| x.kind() == "tag_name")
    } else {
        None
    };
    let block = matches!(
        k,
        "block"
            | "statement_block"
            | "function_body"
            | "code_block"
            | "class_body"
            | "closure_expression"
            | "lambda_literal"
    );
    let mut children = vec![];
    let scoped = id.is_some() || tag.is_some() || block;
    let mut cursor = n.walk();
    for c in n.children(&mut cursor) {
        visit(c, s, f, if scoped { &mut children } else { scopes }, decl)
    }
    if scoped {
        scopes.push(Scope {
            name: id.or(tag).map(|x| literal(x, s)),
            kind: if block { "block" } else { k }.into(),
            line,
            end_line,
            lines: end_line - line + 1,
            children,
        })
    }
}
