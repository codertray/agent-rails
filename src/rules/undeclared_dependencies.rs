use super::*;
pub(super) fn find(root: &Path, file: &str, manifest: &str) -> Option<PathBuf> {
    Path::new(file)
        .ancestors()
        .skip(1)
        .map(|dir| root.join(dir).join(manifest))
        .find(|p| p.is_file() && !p.is_symlink())
}
fn declared(dir: &Path, name: &str, locks: &[&str]) -> Result<bool> {
    for lock in locks {
        let path = dir.join(lock);
        if path.is_file() && !path.is_symlink() {
            let text = fs::read_to_string(path)?;
            if *lock == "package-lock.json"
                && let Ok(v) = serde_json::from_str::<Value>(&text)
                && (v["packages"].get(format!("node_modules/{name}")).is_some()
                    || v["dependencies"].get(name).is_some())
            {
                return Ok(true);
            }
            if text.lines().any(|l| {
                let s = l.trim().trim_start_matches('"');
                s.starts_with(&format!("{name}@"))
                    || s.starts_with(&format!("node_modules/{name}\""))
                    || s.starts_with(&format!("{name} "))
                    || s.starts_with(&format!("name = \"{name}\""))
                    || s.starts_with(&format!("{name}:"))
            }) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
fn check_js(i: &Input, out: &mut Findings, path: &Path) -> Result<()> {
    let Ok(config) = serde_json::from_str::<Value>(&fs::read_to_string(path)?) else {
        return Ok(());
    };
    let dir = path.parent().context("package")?;
    for &n in &i.nodes {
        if !i.new_node(n) {
            continue;
        }
        let src = match n.kind() {
            "import_statement" | "export_statement" => n.child_by_field_name("source"),
            "call_expression"
                if n.child_by_field_name("function")
                    .is_some_and(|x| matches!(i.text(x), "require" | "import")) =>
            {
                n.child_by_field_name("arguments")
                    .and_then(|x| x.named_child(0))
                    .filter(|x| x.kind() == "string")
            }
            _ => None,
        };
        let Some(src) = src else { continue };
        let name = i.text(src).trim_matches(['\'', '"']);
        if name.starts_with(['.', '/', '#', '~']) || name.starts_with("@/") || name.contains(':') {
            continue;
        }
        let id = name
            .split('/')
            .take(if name.starts_with('@') { 2 } else { 1 })
            .collect::<Vec<_>>()
            .join("/");
        if "assert async_hooks buffer child_process cluster console constants crypto dgram
diagnostics_channel dns domain events fs http http2 https module net os path
perf_hooks process punycode querystring readline repl stream string_decoder sys timers
tls trace_events tty url util v8 vm wasi worker_threads zlib"
            .split_whitespace()
            .any(|x| x == id)
            || config["name"] == id
        {
            continue;
        }
        if ![
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ]
        .iter()
        .any(|k| config[*k].get(&id).is_some())
            && !declared(
                dir,
                &id,
                &[
                    "package-lock.json",
                    "yarn.lock",
                    "pnpm-lock.yaml",
                    "bun.lock",
                ],
            )?
        {
            out.node(
                src,
                "An imported package is absent from the local manifest and lockfiles.",
            );
        }
    }
    Ok(())
}
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if i.added.is_empty() {
        return Ok(());
    }
    if i.file.language == "swift"
        && let Some(path) = find(i.root, i.path(), "Package.swift")
    {
        swift(i, out, &path)?;
    }
    match i.file.language.as_str() {
        "javascript" | "typescript" | "astro" => {
            if let Some(path) = find(i.root, i.path(), "package.json") {
                check_js(i, out, &path)?
            }
        }
        "go" => {
            if let Some(path) = find(i.root, i.path(), "go.mod") {
                let text = fs::read_to_string(&path)?;
                for &n in &i.nodes {
                    if n.kind() != "import_spec" || !i.new_node(n) {
                        continue;
                    }
                    if let Some(src) = n.child_by_field_name("path") {
                        let name = i.text(src).trim_matches(['"', '`']);
                        if name.split('/').next().is_some_and(|m| m.contains('.'))
                            && !text.split_whitespace().any(|m| {
                                m.contains('.') && (m == name || name.starts_with(&format!("{m}/")))
                            })
                        {
                            let mut found = false;
                            for prefix in Path::new(name).ancestors().filter_map(Path::to_str) {
                                if declared(path.parent().context("module")?, prefix, &["go.sum"])?
                                {
                                    found = true;
                                    break;
                                }
                            }
                            if !found {
                                out.node(n, "An imported module is absent from go.mod and go.sum.")
                            }
                        }
                    }
                }
            }
        }
        "rust" => {
            if let Some(path) = find(i.root, i.path(), "Cargo.toml") {
                let manifest = fs::read_to_string(&path)?.replace('-', "_");
                for &n in &i.nodes {
                    if n.kind() != "use_declaration" || !i.new_node(n) {
                        continue;
                    }
                    let Some(m) = pattern!(r"\buse\s+(\w+)::").captures(i.text(n)) else {
                        continue;
                    };
                    let id = &m[1];
                    if matches!(id, "crate" | "self" | "super" | "std" | "alloc" | "core")
                        || manifest
                            .split(|c: char| !c.is_alphanumeric() && c != '_')
                            .any(|s| s == id)
                    {
                        continue;
                    }
                    let dir = path.parent().context("crate")?;
                    if [
                        dir.to_owned(),
                        dir.join("src"),
                        i.root.join(i.path()).parent().unwrap().to_owned(),
                    ]
                    .iter()
                    .any(|base| base.join(format!("{id}.rs")).exists() || base.join(id).is_dir())
                    {
                        continue;
                    }
                    if !declared(dir, id, &["Cargo.lock"])?
                        && !declared(dir, &id.replace('_', "-"), &["Cargo.lock"])?
                    {
                        out.node(
                            n,
                            "An imported crate is absent from the local manifest and lockfile.",
                        )
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn swift(i: &Input, out: &mut Findings, path: &Path) -> Result<()> {
    let mut data = fs::read_to_string(path)?;
    let dir = path.parent().context("Swift package")?;
    let lock = dir.join("Package.resolved");
    if lock.is_file() && !lock.is_symlink() {
        data.push_str(&fs::read_to_string(lock)?)
    }
    let known: BTreeSet<_> = data
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::to_ascii_lowercase)
        .collect();
    let system = "Swift SwiftUI Foundation FoundationNetworking FoundationXML CoreFoundation AppKit
UIKit WatchKit WidgetKit WebKit ObjectiveC PackageDescription Darwin Glibc Dispatch
Combine XCTest Testing SwiftData CoreData CoreGraphics Cocoa AVKit AVFoundation
CoreAudio Metal MetalKit MapKit CoreLocation CoreText QuartzCore CoreImage Vision
CloudKit UniformTypeIdentifiers Photos PhotosUI StoreKit Network NaturalLanguage
Security Speech Accessibility PDFKit OSLog os CryptoKit AuthenticationServices
UserNotifications CoreBluetooth AudioToolbox AppIntents HealthKit SwiftTesting
Synchronization Observation";
    for &n in &i.nodes {
        if n.kind() != "import_declaration" || !i.new_node(n) {
            continue;
        }
        let Some(import) = pattern!(
            r"\bimport\s+(?:(?:class|struct|enum|func|protocol|var|let|typealias)\s+)?(\w+)"
        )
        .captures(i.text(n)) else {
            continue;
        };
        let name = &import[1];
        if !system.split_whitespace().any(|s| s == name)
            && !known.contains(&name.to_ascii_lowercase())
            && !dir.join("Sources").join(name).is_dir()
        {
            out.node(n, "Verify this module against the Swift package or SDK.");
        }
    }
    Ok(())
}
