use super::*;
pub fn locate(path: &Path) -> Result<(PathBuf, String)> {
    let abs = path.canonicalize()?;
    let parent = abs.parent().context("parent")?;
    let root = parent
        .ancestors()
        .find(|p| p.join("agent-rails.toml").is_file() || p.join(".git").exists())
        .unwrap_or(parent);
    Ok((
        root.into(),
        abs.strip_prefix(root)?.to_str().context("path")?.into(),
    ))
}
pub fn scan(root: &Path) -> Result<Index> {
    let root = root.canonicalize()?;
    let cfg = rules::load(&root)?;
    let mut idx = index(&root)?;
    idx.privacy = rules::private_data::patterns(&root, &cfg)?;
    Ok(idx)
}
pub(super) fn index(root: &Path) -> Result<Index> {
    selected(root, "")
}
fn generated(name: &std::ffi::OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(
            "dist"
                | "node_modules"
                | "build"
                | "target"
                | ".build"
                | "DerivedData"
                | ".astro"
                | ".next"
                | "coverage"
                | ".nuxt"
                | ".output"
                | ".turbo"
                | ".vite"
                | ".svelte-kit"
        )
    )
}
pub(super) fn include_entry(e: &walkdir::DirEntry) -> bool {
    e.depth() == 0
        || !e.file_type().is_dir()
        || !(generated(e.file_name())
            || matches!(e.file_name().to_str(), Some(".git" | ".agent-rails")))
}
pub fn outline_file(file: &Path, line: Option<usize>) -> Result<Value> {
    let (root, key) = locate(file)?;
    let cfg = rules::load(&root)?;
    let mut idx = selected(&root, &key)?;
    idx.privacy = rules::private_data::patterns(&root, &cfg)?;
    idx.outline(&key, line)
}
pub(super) fn selected(root: &Path, key: &str) -> Result<Index> {
    ensure!(root.is_dir());
    // Explicit files in generated directories must never enter the project cache.
    let isolated = Path::new(key)
        .parent()
        .is_some_and(|p| p.iter().any(generated));
    let start = if isolated {
        root.join(key)
    } else {
        root.to_owned()
    };
    let cache = root.join(".agent-rails/cache");
    let path = cache.join("v7.json");
    let mut old: Index = if isolated {
        Index::default()
    } else {
        fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    };
    let mut idx = Index::default();
    let mut changed = BTreeSet::new();
    for e in WalkDir::new(&start).into_iter().filter_entry(include_entry) {
        let e = e?;
        let file = e
            .path()
            .strip_prefix(root)?
            .to_str()
            .context("path")?
            .to_owned();
        let marker = match e.file_name().to_str().unwrap_or_default() {
            "Cargo.toml" => "rust",
            "go.mod" => "go",
            "package.json" => "javascript",
            x if x.ends_with(".xcodeproj") => "swift",
            _ => "",
        };
        if !marker.is_empty() {
            idx.languages.insert(marker.into());
        }
        if !e.file_type().is_file() {
            continue;
        }
        if let Some((lang, g)) = grammar(&file) {
            idx.languages.insert(lang.into());
            let s = fs::read_to_string(e.path())?;
            let hash = blake3::hash(s.as_bytes()).to_string();
            if let Some(f) = old.files.remove(&file).filter(|f| f.hash == hash) {
                idx.files.insert(file, f);
                continue;
            }
            changed.insert(file.clone());
            let mut f = File {
                file: file.clone(),
                language: lang.into(),
                hash,
                lines: s.lines().count(),
                ..Default::default()
            };
            if file.ends_with(".xcproj") || file.ends_with(".pbxproj") {
                rules::xcode_settings::parse(&mut f, &s)?
            } else {
                let mut parser = tree_sitter::Parser::new();
                parser.set_language(&g)?;
                let tree = parser.parse(&s, None).context("parse")?;
                let mut scopes = vec![];
                visit(tree.root_node(), &s, &mut f, &mut scopes, None);
                f.scopes = scopes;
            }
            idx.files.insert(file, f);
        } else {
            let extension = e
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .filter(|e| !e.is_empty())
                .map(|e| format!(".{e}"))
                .unwrap_or_default();
            idx.unsupported.insert(file, extension);
        }
    }
    changed.extend(old.files.into_keys());
    // Keep unresolved edges so creating a previously absent module updates its importers.
    idx.potential = old.potential;
    idx.dependents = old.dependents;
    let mut affected = changed.clone();
    for path in &changed {
        if let Some(users) = idx.potential.get(path) {
            affected.extend(users.iter().cloned());
        }
    }
    if !changed.is_empty() {
        for graph in [&mut idx.potential, &mut idx.dependents] {
            graph.retain(|_, users| {
                users.retain(|user| !affected.contains(user));
                !users.is_empty()
            });
        }
    }
    for file in &affected {
        let Some(f) = idx.files.get(file) else {
            continue;
        };
        for import in &f.imports {
            let mut base = PathBuf::new();
            for component in Path::new(file).parent().unwrap().join(import).components() {
                match component {
                    std::path::Component::ParentDir => {
                        base.pop();
                    }
                    std::path::Component::CurDir => {}
                    _ => base.push(component),
                }
            }
            let mut resolved = false;
            for stem in [base.clone(), base.join("index"), base.join("mod")] {
                for ext in ["", "js", "jsx", "ts", "tsx", "rs", "swift", "go", "html"] {
                    let target = if ext.is_empty() {
                        stem.clone()
                    } else {
                        stem.with_extension(ext)
                    };
                    let name = target.to_string_lossy().into_owned();
                    if &name == file {
                        continue;
                    }
                    idx.potential
                        .entry(name.clone())
                        .or_default()
                        .insert(file.clone());
                    if idx.files.contains_key(&name) {
                        idx.dependents.entry(name).or_default().insert(file.clone());
                        resolved = true;
                        break;
                    }
                }
                if resolved {
                    break;
                }
            }
        }
    }
    if isolated {
        return Ok(idx);
    }
    if !changed.is_empty() || idx.languages != old.languages || !path.exists() {
        fs::create_dir_all(&cache)?;
        let mut tmp = tempfile::NamedTempFile::new_in(cache)?;
        std::io::Write::write_all(&mut tmp, &serde_json::to_vec(&idx)?)?;
        tmp.persist(path)?;
    }
    Ok(idx)
}
