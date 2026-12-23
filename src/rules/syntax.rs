use super::*;
use tree_sitter::{Parser, Tree};

fn parse(source: &[u8], lang: Language) -> Result<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&lang)?;
    parser.parse(source, None).context("syntax")
}

fn masked(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .map(|&c| if c == b'\n' { c } else { b' ' })
        .collect()
}

// Keep byte offsets identical in both projections so all diagnostics point
// into the original file, including files with multibyte characters.
pub(super) fn trees(path: &str, source: &str) -> Result<Vec<Tree>> {
    if path.ends_with(".astro") {
        let bytes = source.as_bytes();
        let mut trees = vec![];
        let mut html = bytes.to_vec();
        if let Some(front) =
            pattern!(r"(?s)\A(?:\x{FEFF})?---[ \t]*\r?\n(.*?)\r?\n---[ \t]*(?:\r?\n|$)")
                .captures(source)
        {
            let region = front.get(1).context("frontmatter")?;
            let end = front.get(0).unwrap().end();
            let mut code = masked(&bytes[..end]);
            code[region.range()].copy_from_slice(&bytes[region.range()]);
            html[..end].copy_from_slice(&masked(&bytes[..end]));
            trees.push(parse(
                &code,
                tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            )?);
        }
        trees.push(parse(&html, tree_sitter_html::LANGUAGE.into())?);
        return Ok(trees);
    }
    match grammar(path) {
        Some((_, lang)) if !path.ends_with("proj") => Ok(vec![parse(source.as_bytes(), lang)?]),
        _ => Ok(vec![]),
    }
}

pub(super) fn collect<'t>(node: Node<'t>, nodes: &mut Vec<Node<'t>>) {
    nodes.push(node);
    for child in node.named_children(&mut node.walk()) {
        collect(child, nodes)
    }
}
