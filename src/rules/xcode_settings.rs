use super::*;
pub(super) struct Check;
pub(crate) fn parse(f: &mut File, s: &str) -> Result<()> {
    let re = regex::Regex::new(
        r#"(?s:/\*.*?\*/)|//[^\n]*|(LastUpgradeCheck|STRING_CATALOG_GENERATE_SYMBOLS|LOCALIZATION_PREFERS_STRING_CATALOGS|ENABLE_USER_SCRIPT_SANDBOXING|ASSETCATALOG_COMPILER_GENERATE_SWIFT_ASSET_SYMBOL_EXTENSIONS|DEAD_CODE_STRIPPING|(?:CLANG|GCC)_WARN_\w+)\s*=\s*"?([\w.]+)"#,
    )?;
    let mut add = |name: &str, value: &str, i: usize| {
        let bad = if matches!(name, "last-upgrade" | "LastUpgradeCheck") {
            value
                .parse::<f64>()
                .is_ok_and(|v| v < if v < 100.0 { 27.2 } else { 2720.0 })
        } else {
            matches!(value, "NO" | "0" | "false")
        };
        if bad {
            f.settings.push((
                name.to_string(),
                s[..i].lines().count() + usize::from(i == 0 || s[..i].ends_with('\n')),
                s[..i].rsplit('\n').next().unwrap().len() + 1,
            ))
        }
    };
    if f.file.ends_with(".xcproj") {
        let v: Value = serde_json::from_str(s)?;
        ensure!(v.is_object());
        if let Some(x) = v.get("last-upgrade") {
            add(
                "last-upgrade",
                x.to_string().trim_matches('"'),
                s.find("last-upgrade").unwrap_or(0),
            )
        }
    } else {
        for m in re.captures_iter(s) {
            if let Some(key) = m.get(1) {
                add(&m[1], &m[2], key.start())
            }
        }
    }
    Ok(())
}
impl Rule for Check {
    fn run(&self, f: &File, p: &Params, out: &mut Vec<Value>) -> Result<()> {
        if p.xcode {
            for (name, line, col) in &f.settings {
                out.push(warn(
                    f,
                    "xcode_settings",
                    *line,
                    *col,
                    name.len(),
                    &format!("Review outdated or disabled Xcode setting {name}."),
                ))
            }
        }
        Ok(())
    }
}
