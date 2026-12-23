# Agent Rails

Local structural analysis and linting for Swift, JavaScript, TypeScript, HTML, Go and Rust. Build with Rust 1.90 or later. The integration suite also needs Python 3.9 or later and a Git checkout.

```sh
cargo test --locked
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
agent-rails init --lang swift demo
agent-rails scan demo --json
agent-rails check demo --profile strict --json
agent-rails outline demo/View.swift --line 5
agent-rails refs navbar demo --mode term --json
agent-rails watch demo --json --deep
```

Init writes only missing configs. Add your own source files before using outline. Directory commands use the given directory as root. File commands use the closest containing config or Git root, falling back to the file's parent.

The JSON reports from `scan` and `check` list all files unsupported by the structural index in `unsupported` with a relative `path` and dotted `extension` (empty for extensionless files). The list contains no file contents. Ignored directories are omitted.

## Project review

See [project review rules](REVIEW-RULES.md) for the new rule IDs, default settings, examples, Git comparison behavior and framework coverage. Use `check --json` to see partial Astro checks and all unsupported paths.

## Configuration

Without a config the CLI checks all supported languages with the default native rules. Init enables SwiftLint for Swift and Biome for web projects. Example agent-rails.toml follows.

```toml
profile = "default"
languages = ["swift", "typescript"]
trust = false

[rules.max_file_lines]
max_lines = 500

[swift.max_identifier_length]
max_length = 40

[rules.banned_slop_suffixes]
suffixes = ["CheckerHandler", "ManagerHelper", "ServiceWrapper"]

[rules.xcode_settings]
enabled = true

[linters]
swiftlint = true
biome = true
markuplint = false
swiftc = false
xcodebuild = false
```

Each rule accepts enabled. Language tables override global rules. Limits default to 250 physical lines and 30 Unicode scalars per declaration name, or 40 for Swift. The minimum name limit is 15. The upgrade warning threshold is Xcode 27.2 (2720). Strict promotes native warnings. Exit 0 means no errors, 1 means errors, and 2 means invalid input or failed execution. Diagnostics omit tool messages and code excerpts.

The native identifier limit exempts test functions in both profiles. It recognizes names such as `testLogin`, `_testLogin`, `test_login`, `login_test` and `TestLogin`, along with annotations such as `@Test`, `@test`, `#[test]` and `#[tokio::test]`. This applies by function name or annotation in any file. Test helpers without those markers, other declarations and other lint rules remain checked.

Swift identifier length checks exempt overrides, known application and web navigation delegate method names, and Objective-C methods in delegate protocols or conforming types. The analyzer uses syntax and protocol names ending in `Delegate`. It does not resolve conformance across files.

Put SwiftLint 0.65.1 and Biome 2.6.11 on PATH when enabled. Optional Markuplint 5.10.0 requires Node 24+. Only enable trust in projects you have reviewed. Deep checks invoke swiftc -typecheck per Swift file or xcodebuild with the selected scheme at the root. The fast lane is the default. Use --lane deep or --lane all for one-shot compiler results. Watch emits a ready event and revision-tagged NDJSON checks. It uses notify with a polling fallback and waits 200 ms for changes to settle.

### Xcode build selection

For a single project at the root, the trusted deep adapter selects the shared scheme matching the project filename and defaults to Debug. If that scheme is absent, specify one explicitly. Point the CLI at a directory with one project. Xcode selects the destination unless you override it. For example, append this table to a config with top-level trust enabled and xcodebuild enabled in the linters table.

```toml
[xcodebuild]
scheme = "MyApp"
configuration = "Debug"
destination = "generic/platform=iOS Simulator"
```

## Report contracts

The import command parses existing reports locally. The Go and Rust commands below describe the expected report producers. Agent Rails does not execute those producers in this release.

```sh
agent-rails import golangci-lint report.json --json
agent-rails import go-vet stdout.txt --stderr stderr.txt --json
agent-rails import clippy messages.ndjson --json
agent-rails import markuplint report.json --json
```

- golangci-lint v2.16.0 uses `golangci-lint run --output.json.path=stdout ./...`
- Go vet uses `go vet -json ./...`
- Clippy uses `cargo clippy --quiet --message-format=json -- --no-deps`

## Default directory exclusions

Project scans, checks, references and watch mode skip nested directories named `dist`, `node_modules`, `build`, `target`, `.build`, `DerivedData`, `coverage`, `.astro`, `.next`, `.nuxt`, `.output`, `.turbo`, `.vite` or `.svelte-kit`. The existing Git and Agent Rails metadata exclusions also apply. Names match whole directory components. Explicitly targeting a file with check or outline still works without adding it to the project index. External project builds retain their own dependency handling.

## Index and performance

The cache stores structural metadata in .agent-rails/cache. Each scan hashes files, reparses changed content and refreshes affected dependency edges. Locations are one-based. Tree-sitter columns count UTF-8 bytes. Symbol search lists same-name candidates in path and source order. Module resolution is lexical and handles local paths, common extensions and directory indexes. Package aliases, generated declarations and compiler-level type resolution are outside this analysis.

Run `python3 bench/run.py` after a release build with both pinned fast tools on PATH. Each series launches 21 fresh processes against a primed 50-file project. The script checks median, nearest-rank p95 and maximum, enforcing the budgets without discarding outliers.

## Repository privacy check

Enable `[rules.private_data]` with `enabled = true` for any project. Native checks default to **no sibling matching**. Opt in separately with `[rules.sibling_folders]` and `enabled = true`. Store private names outside version control using the Git-local file or environment variable below. The optional `terms` array in the privacy table is best suited to untracked configuration.

The standalone release guard uses the same Rust matcher. The Python wrapper preserves its original behavior for existing contributors. The following environment setting applies only to that wrapper.

Run `python3 scripts/check_privacy.py` from the repository root, or use `cargo test --locked`. The release test checks Git-tracked filenames, staged contents and working copies. Run it again after staging new files. A match fails the check without printing the matched text. A filename containing a private term is redacted.

The check discovers the host name, macOS computer and local host names, home and checkout paths, and immediate sibling directory names at runtime. It reads no files in sibling projects. Inferred sibling names use whole-word matching with a four-character minimum. The check also recognizes common absolute home and temporary path prefixes.

If a sibling directory has a common name such as `rust`, it can flag legitimate references to Rust. To disable only sibling-name discovery, add this line to the repository root’s ignored `.env` file.

```dotenv
AGENT_RAILS_CHECK_SIBLINGS=false
```

The standalone wrapper default is `true`. A setting in the process environment takes precedence over `.env`. Machine names, paths and explicit private terms are always checked.

For additional aliases and project names, put one term per line in the local file returned by `git rev-parse --git-path info/agent-rails-private`. This file is outside the working tree. Other clones and CI do not inherit it. Set `AGENT_RAILS_PRIVATE_TERMS` as a multiline secret to supply additional terms there.
