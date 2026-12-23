use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tree_sitter::{Language, Node};
use walkdir::WalkDir;
fn grammar(path: &str) -> Option<(&'static str, Language)> {
    Some(match path.rsplit('.').next()? {
        "xcproj" | "pbxproj" | "swift" => ("swift", tree_sitter_swift::LANGUAGE.into()),
        "js" | "jsx" | "mjs" | "cjs" => ("javascript", tree_sitter_javascript::LANGUAGE.into()),
        "ts" | "mts" | "cts" => (
            "typescript",
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        ),
        "tsx" => ("typescript", tree_sitter_typescript::LANGUAGE_TSX.into()),
        "html" | "htm" => ("html", tree_sitter_html::LANGUAGE.into()),
        "go" => ("go", tree_sitter_go::LANGUAGE.into()),
        "rs" => ("rust", tree_sitter_rust::LANGUAGE.into()),
        _ => return None,
    })
}
use anyhow::ensure;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};
#[derive(Default, Serialize, Deserialize)]
pub struct File {
    file: String,
    language: String,
    nodes: usize,
    errors: usize,
    lines: usize,
    settings: Vec<(String, usize, usize)>,
    hash: String,
    scopes: Vec<Scope>,
    symbols: Vec<Symbol>,
    imports: BTreeSet<String>,
    exports: BTreeSet<String>,
    chains: Vec<Chain>,
}
#[derive(Serialize, Deserialize)]
struct Chain {
    name: String,
    line: usize,
    end_line: usize,
}
#[derive(Serialize, Deserialize)]
struct Symbol {
    name: String,
    line: usize,
    column: usize,
    definition: bool,
    test_function: bool,
    framework_method: bool,
    term: bool,
}
#[derive(Serialize, Deserialize)]
struct Scope {
    name: Option<String>,
    kind: String,
    line: usize,
    end_line: usize,
    lines: usize,
    children: Vec<Scope>,
}
mod analyze;
mod swift_methods;
mod test_functions;
use analyze::visit;
#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    #[serde(skip)]
    privacy: Option<regex::Regex>,
    #[serde(skip)]
    unsupported: BTreeMap<String, String>,
    files: BTreeMap<String, File>,
    languages: BTreeSet<String>,
    potential: BTreeMap<String, BTreeSet<String>>,
    dependents: BTreeMap<String, BTreeSet<String>>,
}
mod cache;
use cache::index;
pub use cache::{locate, outline_file, scan};
impl Index {
    fn public(&self, mut value: Value) -> Value {
        if let Some(re) = &self.privacy {
            rules::private_data::redact(&mut value, re);
        }
        value
    }
    fn unsupported_report(&self) -> Vec<Value> {
        self.unsupported
            .iter()
            .map(|(path, extension)| json!({"path":path,"extension":extension}))
            .collect()
    }
    pub fn report(&self) -> Value {
        self.public(json!({"unsupported":self.unsupported_report(),"files":self.files.values().map(|f|json!({"file":f.file,"language":f.language,"nodes":f.nodes,"errors":f.errors,"lines":f.lines,"imports":f.imports,"exports":f.exports})).collect::<Vec<_>>(),"languages":self.languages,"dependents":self.dependents}))
    }
    pub fn refs(&self, name: &str, term: bool) -> Value {
        let mut matches = vec![];
        let mut candidates = vec![];
        for f in self.files.values() {
            for x in &f.symbols {
                if x.name == name && (term || !x.term) {
                    let v = json!({"file":f.file,"line":x.line,"column":x.column,"definition":x.definition});
                    if x.definition {
                        candidates.push(v.clone())
                    }
                    matches.push(v)
                }
            }
        }
        self.public(json!({"matches":matches,"candidates":candidates}))
    }
    pub fn outline(&self, file: &str, line: Option<usize>) -> Result<Value> {
        let f = self.files.get(file).context("unknown file")?;
        let mut inside = vec![];
        let mut text = String::new();
        let mut connected = None;
        if let Some(l) = line {
            ensure!(l > 0 && l <= f.lines);
            let mut scopes = &f.scopes;
            while let Some(scope) = scopes.iter().find(|x| x.line <= l && l <= x.end_line) {
                if let Some(n) = &scope.name {
                    inside.push(n.as_str())
                }
                scopes = &scope.children
            }
            text = format!("Line {l} of {}.", f.lines);
            if !inside.is_empty() {
                text += &format!(" Inside {}.", inside.join(", "))
            }
            connected = f
                .chains
                .iter()
                .filter(|x| x.line < l && l <= x.end_line)
                .max_by_key(|x| x.line);
            if let Some(c) = connected {
                text += &format!(" Connected to {} on line {}.", c.name, c.line)
            }
        }
        Ok(
            self.public(json!({"file":file,"lines":f.lines,"scopes":f.scopes,"inside":inside,"line":line,"text":text,"connected":connected})),
        )
    }
}
mod rules;
pub use rules::{check, init, release_privacy};
pub mod adapters;
mod watch;
pub use watch::watch;
