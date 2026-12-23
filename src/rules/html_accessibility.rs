use super::*;
use adapters::{LinterAdapter, Tool};

pub(super) fn run(
    root: &Path,
    idx: &Index,
    key: &str,
    c: &Config,
    ds: &mut Vec<Value>,
) -> Result<()> {
    let setting = c
        .local("html")
        .and_then(|s| s.html_accessibility.as_ref())
        .or(c.rules.html_accessibility.as_ref());
    if !setting.and_then(|s| s.enabled).unwrap_or(false)
        || c.languages
            .as_ref()
            .is_some_and(|ls| !ls.iter().any(|l| l == "html"))
    {
        return Ok(());
    }
    let files: Vec<_> = idx
        .files
        .values()
        .filter(|f| f.language == "html" && (key.is_empty() || key == f.file))
        .collect();
    if files.is_empty() {
        return Ok(());
    }
    let mut config = tempfile::Builder::new().suffix(".json").tempfile()?;
    config.write_all(br#"{"extends":["markuplint:a11y"]}"#)?;
    for name in ["biome", "markuplint"] {
        let tool = Tool(name.to_string());
        tool.probe(root)
            .with_context(|| format!("Required linter {name} is unavailable or incompatible"))?;
        for f in &files {
            let ctx = adapters::Context {
                root,
                file: &f.file,
            };
            let result = tool.run_configured(
                ctx,
                &c.xcodebuild,
                Some(config.path().to_str().context("config")?),
            )?;
            for d in result.diagnostics {
                if !ds.contains(&d) {
                    ds.push(d)
                }
            }
        }
    }
    Ok(())
}
