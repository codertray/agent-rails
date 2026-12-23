use super::*;
use notify::{RecursiveMode, Watcher};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
fn emit(mut v: Value, lane: &str, revision: u64, status: i32) {
    v["event"] = json!("check");
    v["lane"] = json!(lane);
    v["revision"] = json!(revision);
    v["status"] = json!(status);
    println!("{v}")
}
fn pass(root: &Path, lane: &str) -> (Value, i32) {
    check(root, None, lane).unwrap_or_else(|_| (json!({"error":"Check failed"}), 2))
}
fn snapshot(root: &Path) -> Result<BTreeMap<PathBuf, (u64, std::time::SystemTime)>> {
    let mut map = BTreeMap::new();
    for e in WalkDir::new(root)
        .into_iter()
        .filter_entry(cache::include_entry)
    {
        let entry = e?;
        let name = entry.file_name().to_string_lossy();
        if entry.file_type().is_file()
            && (grammar(&name).is_some()
                || rules::paths::framework(&name)
                || rules::paths::manifest(&name)
                || rules::paths::lock(&name)
                || rules::paths::lint(&name)
                || name.starts_with(".env")
                || rules::paths::ci(&entry.path().strip_prefix(root)?.to_string_lossy())
                || matches!(
                    &*name,
                    "agent-rails.toml"
                        | ".swiftlint.yml"
                        | "biome.json"
                        | "Cargo.toml"
                        | "go.mod"
                        | "package.json"
                ))
        {
            let meta = entry.metadata()?;
            map.insert(entry.into_path(), (meta.len(), meta.modified()?));
        }
    }
    Ok(map)
}
pub fn watch(dir: &Path, deep: bool) -> Result<i32> {
    let root = dir.canonicalize()?;
    ensure!(root.is_dir());
    let (tx, rx) = mpsc::channel();
    let handler = move |event: notify::Result<notify::Event>| {
        if tx.send(event).is_err() {
            eprintln!("Watch event receiver closed.");
        }
    };
    let _watcher: Box<dyn Watcher> =
        match notify::recommended_watcher(handler.clone()).and_then(|mut w| {
            w.watch(&root, RecursiveMode::Recursive)?;
            Ok(w)
        }) {
            Ok(w) => Box::new(w),
            Err(_) => {
                let mut w = notify::PollWatcher::new(
                    handler,
                    notify::Config::default().with_poll_interval(Duration::from_millis(50)),
                )?;
                w.watch(&root, RecursiveMode::Recursive)?;
                Box::new(w)
            }
        };
    let (done, results) = mpsc::channel();
    let mut state = snapshot(&root)?;
    let mut previous = scan(&root)?.dependents;
    let mut dirty = BTreeSet::new();
    let mut rev = 0u64;
    let mut deadline = None;
    println!("{}", json!({"event":"ready"}));
    loop {
        if let Ok(event) = rx.recv_timeout(Duration::from_millis(40)) {
            event?;
        }
        let current = snapshot(&root)?;
        if current != state {
            for path in state.keys().chain(current.keys()) {
                if state.get(path) != current.get(path) {
                    dirty.insert(
                        path.strip_prefix(&root)?
                            .to_str()
                            .context("path")?
                            .to_owned(),
                    );
                }
            }
            state = current;
            deadline = Some(Instant::now() + Duration::from_millis(200))
        }
        if deadline.is_some_and(|t| Instant::now() >= t) {
            deadline = None;
            rev += 1;
            let mut subset = dirty.clone();
            for key in &dirty {
                if let Some(deps) = previous.get(key) {
                    subset.extend(deps.iter().cloned())
                }
            }
            let all = dirty.iter().any(|p| grammar(p).is_none());
            dirty.clear();
            let (v, s) = index(&root)
                .and_then(|idx| {
                    previous = idx.dependents;
                    rules::check_subset(&root, None, "fast", (!all).then_some(&subset))
                })
                .unwrap_or_else(|_| (json!({"error":"Check failed"}), 2));
            emit(v, "fast", rev, s);
            if deep {
                let root = root.clone();
                let done = done.clone();
                thread::spawn(move || {
                    if done.send((rev, pass(&root, "deep"))).is_err() {
                        eprintln!("Watch result receiver closed.");
                    }
                });
            }
        }
        while let Ok((r, (v, s))) = results.try_recv() {
            if r == rev && deadline.is_none() && snapshot(&root)? == state {
                emit(v, "deep", r, s)
            }
        }
    }
}
