use super::*;
#[derive(Default)]
pub(super) struct Groups(BTreeMap<String, Vec<(String, usize, usize, bool)>>);
fn normalize(n: Node, s: &str, ids: &mut BTreeMap<String, usize>, hash: &mut blake3::Hasher) {
    if n.kind().ends_with("comment") {
        return;
    }
    hash.update(n.kind().as_bytes());
    hash.update(&[0]);
    if n.child_count() == 0 {
        let token = &s[n.byte_range()];
        if matches!(
            n.kind(),
            "identifier" | "simple_identifier" | "shorthand_property_identifier"
        ) {
            let next = ids.len();
            hash.update(&ids.entry(token.into()).or_insert(next).to_le_bytes());
        } else {
            hash.update(token.as_bytes());
        }
    } else {
        for c in n.children(&mut n.walk()) {
            normalize(c, s, ids, hash)
        }
    }
    hash.update(&[255]);
}
impl Groups {
    pub fn record(&mut self, i: &Input, min: usize, selected: bool) {
        for &n in &i.nodes {
            if !matches!(
                n.kind(),
                "block"
                    | "statement_block"
                    | "function_body"
                    | "element"
                    | "jsx_element"
                    | "lambda_literal"
            ) {
                continue;
            }
            let start = n.start_position().row + 1;
            let end = n.end_position().row + 1;
            if end - start + 1 < min || n.named_child_count() == 0 {
                continue;
            }
            let mut hash = blake3::Hasher::new();
            hash.update(i.file.language.as_bytes());
            normalize(n, i.source, &mut BTreeMap::new(), &mut hash);
            self.0
                .entry(hash.finalize().to_string())
                .or_default()
                .push((i.path().into(), start, end, selected));
        }
    }
    pub fn finish(self, ds: &mut Vec<Value>) {
        for group in self.0.values() {
            if group.iter().all(|x| x.0 == group[0].0) {
                continue;
            }
            for (path, start, end, selected) in group {
                if *selected {
                    let f = File {
                        file: path.clone(),
                        ..Default::default()
                    };
                    let mut d = warn(
                        &f,
                        "duplicate_code",
                        *start,
                        1,
                        0,
                        "A structurally identical block appears in another file.",
                    );
                    d["end_line"] = json!(end);
                    ds.push(d)
                }
            }
        }
    }
}
