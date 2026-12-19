use super::*;
pub(super) fn diag(
    tool: &str,
    file: &str,
    line: u64,
    col: u64,
    sev: &str,
    id: &str,
) -> Result<Value> {
    ensure!(!file.is_empty() && line > 0 && col > 0);
    let severity = match sev.to_lowercase().as_str() {
        "error" | "fatal" | "failure" => "error",
        "warning" | "warn" => "warning",
        "info" | "information" | "hint" | "note" | "help" => "info",
        _ => anyhow::bail!("severity"),
    };
    let lane = if matches!(tool, "swiftlint" | "markuplint" | "biome") {
        "fast"
    } else {
        "deep"
    };
    ensure!(
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-/.:".contains(c))
    );
    Ok(
        json!({"file":file,"line":line,"column":col,"end_line":line,"end_column":col,"source":tool,"rule_id":id,"severity":severity,"original_severity":severity,"promoted":false,"lane":lane,"message":"Review the reported lint or compiler rule."}),
    )
}
fn num(v: &Value) -> Result<u64> {
    v.as_u64().context("position")
}
fn string(v: &Value) -> Result<&str> {
    v.as_str().context("string")
}
fn list(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().context("list")
}
pub(super) fn parse(tool: &str, data: &str, file: &str, s: &str) -> Result<Vec<Value>> {
    let mut ds = vec![];
    if tool == "clippy" {
        for line in data.lines() {
            let v: Value = serde_json::from_str(line)?;
            if string(&v["reason"])? != "compiler-message" {
                continue;
            }
            let m = &v["message"];
            let id = m["code"]["code"].as_str().unwrap_or("compiler");
            let spans = list(&m["spans"])?;
            if spans.is_empty() {
                let mut d = diag(tool, "package", 1, 1, string(&m["level"])?, id)?;
                for k in ["file", "line", "column", "end_line", "end_column"] {
                    d[k] = Value::Null
                }
                ds.push(d);
                continue;
            }
            let p = spans
                .iter()
                .find(|x| x["is_primary"] == true)
                .context("span")?;
            let mut d = diag(
                tool,
                string(&p["file_name"])?,
                num(&p["line_start"])?,
                num(&p["column_start"])?,
                string(&m["level"])?,
                id,
            )?;
            d["end_line"] = json!(num(&p["line_end"])?);
            d["end_column"] = json!(num(&p["column_end"])?);
            ds.push(d)
        }
        return Ok(ds);
    }
    let v: Value = serde_json::from_str(data)?;
    match tool {
        "swiftlint" => {
            for x in list(&v)? {
                ds.push(diag(
                    tool,
                    file,
                    num(&x["line"])?,
                    x["character"].as_u64().unwrap_or(1),
                    string(&x["severity"])?,
                    string(&x["rule_id"])?,
                )?)
            }
        }
        "biome" => {
            for x in list(&v["diagnostics"])? {
                let loc = &x["location"];
                let pos = |key: &str, i: usize| -> Result<(u64, u64)> {
                    if loc[key].is_object() {
                        return Ok((num(&loc[key]["line"])?, num(&loc[key]["column"])?));
                    }
                    let pre = s.get(..num(&loc["span"][i])? as usize).context("offset")?;
                    Ok((
                        pre.matches('\n').count() as u64 + 1,
                        pre.rsplit('\n').next().unwrap().len() as u64 + 1,
                    ))
                };
                let (l, c) = pos("start", 0)?;
                let (el, ec) = pos("end", 1)?;
                let mut d = diag(
                    tool,
                    file,
                    l,
                    c,
                    string(&x["severity"])?,
                    string(&x["category"])?,
                )?;
                d["end_line"] = json!(el);
                d["end_column"] = json!(ec);
                ds.push(d)
            }
        }
        "markuplint" => {
            for x in list(&v)? {
                ds.push(diag(
                    tool,
                    if file.is_empty() {
                        string(&x["filePath"])?
                    } else {
                        file
                    },
                    num(&x["line"])?,
                    num(&x["col"])?,
                    string(&x["severity"])?,
                    string(&x["ruleId"])?,
                )?)
            }
        }
        "golangci-lint" => {
            ensure!(v.get("Issues").is_some());
            if !v["Issues"].is_null() {
                for x in list(&v["Issues"])? {
                    let p = &x["Pos"];
                    ds.push(diag(
                        tool,
                        string(&p["Filename"])?,
                        num(&p["Line"])?,
                        num(&p["Column"])?,
                        "error",
                        string(&x["FromLinter"])?,
                    )?)
                }
            }
        }
        "go-vet" => {
            for pkg in v.as_object().context("packages")?.values() {
                for (id, items) in pkg.as_object().context("checks")? {
                    for x in list(items)? {
                        let mut p = string(&x["posn"])?.rsplitn(3, ':');
                        let c = p.next().context("column")?.parse()?;
                        let l = p.next().context("line")?.parse()?;
                        ds.push(diag(tool, p.next().context("file")?, l, c, "error", id)?)
                    }
                }
            }
        }
        _ => anyhow::bail!("unsupported"),
    }
    Ok(ds)
}
pub fn import(tool: &str, path: &Path, stderr: Option<&Path>) -> Result<(Value, i32)> {
    let mut data = fs::read_to_string(path)?;
    let mut ds = vec![];
    if tool == "go-vet" {
        if let Some(p) = stderr {
            data.push('\n');
            data += &fs::read_to_string(p)?;
        }
        let clean = data
            .lines()
            .filter(|l| !l.starts_with("# "))
            .collect::<Vec<_>>()
            .join("\n");
        for item in serde_json::Deserializer::from_str(&clean).into_iter::<Value>() {
            ds.extend(parse(tool, &item?.to_string(), "", "")?)
        }
    } else {
        ensure!(stderr.is_none());
        ds = parse(tool, &data, "", "")?;
    }
    ds.sort_by_cached_key(Value::to_string);
    let code = i32::from(ds.iter().any(|d| d["severity"] == "error"));
    let command = match tool {
        "golangci-lint" => vec!["golangci-lint", "run", "--output.json.path=stdout", "./..."],
        "go-vet" => vec!["go", "vet", "-json", "./..."],
        "clippy" => vec![
            "cargo",
            "clippy",
            "--quiet",
            "--message-format=json",
            "--",
            "--no-deps",
        ],
        "markuplint" => vec!["markuplint", "<file>", "--format", "JSON"],
        _ => anyhow::bail!("unsupported report"),
    };
    Ok((json!({"diagnostics":ds,"command":command}), code))
}
