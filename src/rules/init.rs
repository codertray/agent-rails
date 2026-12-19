use super::*;
pub fn init(dir: &Path, lang: &str, profile: &str) -> Result<Value> {
    ensure!(LANGS.contains(&lang) && matches!(profile, "strict" | "default"));
    fs::create_dir_all(dir)?;
    let mut files = vec![];
    let mut config = format!("profile = {profile:?}\nlanguages = [{lang:?}]\n");
    match lang {
        "swift" => {
            files.push((".swiftlint.yml", "only_rules:\n  - trailing_whitespace\n"));
            config += "[linters]\nswiftlint = true\n"
        }
        "javascript" | "typescript" | "html" => {
            files.push(("biome.json", "{\"linter\":{\"enabled\":true}}\n"));
            config += "[linters]\nbiome = true\n"
        }
        _ => {}
    }
    files.push(("agent-rails.toml", &config));
    let (mut created, mut conflicts) = (vec![], vec![]);
    for (name, body) in files {
        match fs::File::create_new(dir.join(name)) {
            Ok(mut f) => {
                f.write_all(body.as_bytes())?;
                created.push(name)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => conflicts.push(name),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(json!({"created":created,"conflicts":conflicts}))
}
