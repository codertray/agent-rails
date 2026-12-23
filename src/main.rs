use clap::Parser;
use serde_json::json;
use std::path::PathBuf;
#[derive(Parser)]
struct Cli {
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Command,
}
#[derive(clap::Subcommand)]
enum Command {
    Privacy {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        siblings: bool,
    },
    Watch {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        deep: bool,
    },
    Import {
        tool: String,
        report: PathBuf,
        #[arg(long)]
        stderr: Option<PathBuf>,
    },
    Init {
        #[arg(long)]
        lang: String,
        #[arg(long, default_value = "default")]
        profile: String,
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    Check {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        profile: Option<String>,
        #[arg(long,default_value="fast",value_parser=["fast","deep","all"])]
        lane: String,
    },
    Scan {
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    Refs {
        symbol: String,
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long,default_value="symbol",value_parser=["symbol","term"])]
        mode: String,
    },
    Outline {
        file: PathBuf,
        #[arg(long)]
        line: Option<usize>,
    },
}
use agent_rails::*;
fn run(cli: Cli) -> anyhow::Result<i32> {
    let mut status = 0;
    let v = match cli.cmd {
        Command::Privacy { dir, siblings } => return release_privacy(&dir, siblings),
        Command::Watch { dir, deep } => return watch(&dir, deep),
        Command::Import {
            tool,
            report,
            stderr,
        } => {
            let (v, s) = adapters::import(&tool, &report, stderr.as_deref())?;
            status = s;
            v
        }
        Command::Init { lang, profile, dir } => init(&dir, &lang, &profile)?,
        Command::Check {
            path,
            profile,
            lane,
        } => {
            let (v, s) = check(&path, profile.as_deref(), &lane)?;
            status = s;
            v
        }
        Command::Scan { dir } => scan(&dir)?.report(),
        Command::Refs { symbol, dir, mode } => scan(&dir)?.refs(&symbol, mode == "term"),
        Command::Outline { file, line } => outline_file(&file, line)?,
    };
    if cli.json {
        println!("{v}")
    } else {
        for (field, label) in [
            ("unsupported", "Unsupported"),
            ("partial", "Partially checked"),
        ] {
            if let Some(files) = v[field].as_array() {
                for entry in files {
                    if let Some(path) = entry.as_str().or_else(|| entry["path"].as_str()) {
                        println!("{label}  {path}");
                    }
                }
            }
        }
        if let Some(t) = v["text"].as_str() {
            println!("{t}")
        }
        if let Some(ds) = v["diagnostics"].as_array() {
            for d in ds {
                println!(
                    "{}:{}:{} {} [{}] {}",
                    d["file"].as_str().unwrap_or("package"),
                    d["line"],
                    d["column"],
                    d["severity"].as_str().unwrap_or_default(),
                    d["rule_id"].as_str().unwrap_or_default(),
                    d["message"].as_str().unwrap_or_default()
                )
            }
            println!("{} diagnostics", ds.len());
        } else if let Some(ms) = v["matches"].as_array() {
            for m in ms {
                println!(
                    "{}:{}:{} {}",
                    m["file"].as_str().unwrap_or_default(),
                    m["line"],
                    m["column"],
                    if m["definition"] == true {
                        "definition"
                    } else {
                        "reference"
                    }
                )
            }
            println!("{} matches", ms.len())
        } else if let Some(scopes) = v["scopes"].as_array() {
            fn show(scopes: &[serde_json::Value], depth: usize) {
                for x in scopes {
                    println!(
                        "{}{} {}–{}",
                        "  ".repeat(depth),
                        x["name"].as_str().unwrap_or("block"),
                        x["line"],
                        x["end_line"]
                    );
                    if let Some(kids) = x["children"].as_array() {
                        show(kids, depth + 1)
                    }
                }
            }
            println!(
                "{} ({} lines)",
                v["file"].as_str().unwrap_or_default(),
                v["lines"]
            );
            show(scopes, 0)
        } else if let Some(files) = v["files"].as_array() {
            println!("{} files, languages {}", files.len(), v["languages"]);
            for f in files {
                println!(
                    "{}  {} lines, {} parse errors",
                    f["file"].as_str().unwrap_or_default(),
                    f["lines"],
                    f["errors"]
                )
            }
        } else {
            println!("{v:#}")
        }
    }
    Ok(status)
}
fn main() {
    let cli = Cli::parse();
    std::process::exit(run(cli).unwrap_or_else(|e| {
        let message = e.to_string();
        let safe = if message.starts_with("Required linter ") {
            &message
        } else {
            "Invalid input or operation failed"
        };
        println!("{}", json!({"error":safe}));
        2
    }))
}
