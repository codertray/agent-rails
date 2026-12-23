use super::*;

pub(super) fn add(root: &Path, patterns: &mut Vec<String>) -> Result<()> {
    let Some(parent) = root.parent() else {
        return Ok(());
    };
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path() == root || name.starts_with('.') || !entry.file_type()?.is_dir() {
            continue;
        }
        if name.to_ascii_lowercase().ends_with(" site") {
            names.insert(name[..name.len() - 5].to_string());
        }
        names.insert(name);
    }
    for name in names.into_iter().filter(|n| n.chars().count() >= 4) {
        patterns.push(format!(r"(?:^|\W){}(?:\W|$)", regex::escape(&name)));
    }
    Ok(())
}
