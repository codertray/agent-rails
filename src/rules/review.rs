use super::*;
use history::History;
use regex::Regex;

#[derive(Default)]
pub(super) struct Coverage {
    pub partial: Vec<String>,
    pub privacy: Option<Regex>,
}
impl Coverage {
    pub fn redact(&self, ds: &mut [Value]) {
        if let Some(re) = &self.privacy {
            for d in ds {
                if d["file"].as_str().is_some_and(|f| re.is_match(f)) {
                    d["file"] = json!("[redacted]");
                }
            }
        }
    }
}
pub(super) struct Findings<'a> {
    pub file: &'a File,
    pub rule: &'static str,
    pub ds: &'a mut Vec<Value>,
}
impl Findings<'_> {
    pub fn line(&mut self, line: usize, msg: &str) {
        self.ds.push(warn(self.file, self.rule, line, 1, 0, msg))
    }
    pub fn node(&mut self, node: Node, msg: &str) {
        let start = node.start_position();
        let end = node.end_position();
        let mut d = warn(
            self.file,
            self.rule,
            start.row + 1,
            start.column + 1,
            0,
            msg,
        );
        d["end_line"] = json!(end.row + 1);
        d["end_column"] = json!(end.column + 1);
        self.ds.push(d)
    }
}
pub(super) struct Input<'a> {
    pub root: &'a Path,
    pub file: &'a File,
    pub source: &'a str,
    pub in_scope: bool,
    pub old: &'a str,
    pub nodes: Vec<Node<'a>>,
    pub changed: bool,
    pub tracked: bool,
    pub added: BTreeSet<usize>,
}
impl Input<'_> {
    pub fn project(&self) -> bool {
        true
    }
    pub fn code(&self) -> bool {
        self.in_scope
    }
    pub fn path(&self) -> &str {
        &self.file.file
    }
    pub fn text(&self, n: Node) -> &str {
        &self.source[n.byte_range()]
    }
    pub fn new_node(&self, n: Node) -> bool {
        self.added
            .range(n.start_position().row + 1..=n.end_position().row + 1)
            .next()
            .is_some()
    }
    pub fn comments(&self) -> impl Iterator<Item = Node<'_>> {
        self.nodes
            .iter()
            .copied()
            .filter(|n| n.kind().ends_with("comment"))
    }
    pub fn lines(&self) -> impl Iterator<Item = (usize, &str)> {
        self.source.lines().enumerate().map(|(i, s)| (i + 1, s))
    }
}
pub(super) fn added(before: &str, after: &str) -> BTreeSet<usize> {
    let mut old = BTreeMap::new();
    for line in before.lines() {
        *old.entry(line.trim()).or_insert(0) += 1
    }
    after
        .lines()
        .enumerate()
        .filter_map(|(i, s)| {
            let left = old.entry(s.trim()).or_default();
            if *left == 0 {
                Some(i + 1)
            } else {
                *left -= 1;
                None
            }
        })
        .collect()
}
pub(super) fn run(
    root: &Path,
    idx: &Index,
    key: &str,
    subset: Option<&BTreeSet<String>>,
    c: &Config,
    ds: &mut Vec<Value>,
) -> Result<Coverage> {
    let history = History::read(root, false)?;
    let mut coverage = Coverage {
        privacy: private_data::patterns(root, c)?,
        ..Default::default()
    };
    let mut copies = duplicate_code::Groups::default();
    let files: BTreeSet<_> = idx
        .files
        .keys()
        .chain(idx.unsupported.keys())
        .chain(history.old.keys())
        .chain(history.staged.keys())
        .collect();
    for path in files {
        let lang = idx.files.get(path).map(|f| f.language.as_str()).unwrap_or(
            if path.ends_with(".astro") {
                "astro"
            } else {
                ""
            },
        );
        let in_scope = lang.is_empty()
            || c.languages.as_ref().is_none_or(|ls| {
                ls.iter()
                    .any(|x| x == lang || lang == "astro" && x == "html")
            });
        let local = c.local(lang);
        let copy = local
            .and_then(|s| s.duplicate_code.as_ref())
            .or(c.rules.duplicate_code.as_ref());
        let copy_on = in_scope && copy.and_then(|v| v.enabled).unwrap_or(false);
        let selected =
            (key.is_empty() || key == path) && subset.is_none_or(|set| set.contains(path));
        if !selected && (!copy_on || lang.is_empty()) {
            continue;
        }
        let disk = root.join(path);
        let present = idx.files.contains_key(path) || idx.unsupported.contains_key(path);
        if !present && disk.exists() {
            continue;
        }
        let changed = history.changed.contains(path);
        if selected && present && lang == "astro" && in_scope {
            coverage.partial.push(path.clone());
        }
        let extra = File {
            file: path.clone(),
            language: lang.into(),
            ..File::default()
        };
        let file = idx.files.get(path).unwrap_or(&extra);
        let mut out = Findings {
            file,
            rule: "private_data",
            ds,
        };
        let bytes = if present { fs::read(&disk)? } else { vec![] };
        let raw = String::from_utf8_lossy(&bytes);
        let staged = history.staged.get(path).map(String::as_str);
        if selected && let Some(re) = &coverage.privacy {
            private_data::check(re, path, &raw, staged, &mut out);
        }
        let source = if bytes.contains(&0) { "" } else { &raw };
        let before = if changed {
            history.old.get(path).map_or("", String::as_str)
        } else if history.tracked.contains(path) {
            source
        } else {
            ""
        };
        // Review the index separately if subsequent edits hide a staged change.
        let working = source;
        for source in
            std::iter::once(working).chain(staged.filter(|s| *s != working && !s.contains('\0')))
        {
            let mut nodes = vec![];
            let trees = syntax::trees(path, source)?;
            for tree in &trees {
                syntax::collect(tree.root_node(), &mut nodes);
            }
            let input = Input {
                root,
                file,
                source,
                old: before,
                in_scope,
                nodes,
                changed,
                tracked: history.tracked.contains(path),
                added: added(before, source),
            };
            if copy_on && source == working {
                copies.record(
                    &input,
                    copy.and_then(|o| o.min_lines).unwrap_or(10),
                    selected,
                );
            }
            if selected {
                c.inspect(&input, &mut out)?;
            }
        }
    }
    copies.finish(ds);
    Ok(coverage)
}
