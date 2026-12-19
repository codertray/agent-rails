# Phase 1 verification

macOS arm64. Rust 1.100.1 with a separate Rust 1.90.0 compatibility run. The CLI suite runs through the Rust integration harness using Python unittest. Each test creates isolated files or copies committed fixtures and invokes the public executable.

| Command | Exit | Wall seconds |
|---|---:|---:|
| `cargo +1.90.0 test --locked` | 0 | 7.427 |
| `cargo fmt --check` | 0 | 0.074 |
| `cargo test --locked` | 0 | 6.849 |
| `cargo clippy --locked --all-targets -- -D warnings` | 0 | 0.760 |
| `cargo build --release --locked` | 0 | 5.154 |
| `./target/release/agent-rails check . --lane all --json` | 0 | 0.480 |

Both test runs passed 22 CLI cases. Self-check returned `{"diagnostics":[]}`. This repository uses the default native rules. The live SwiftLint and Biome check used a separate temporary project with both tools enabled.

## Red and green runs

1. Grammar fixture scan failed because the executable was absent, then passed for all seven grammar variants.
2. Outline was unrecognized. Index, refs and clean rebuild comparisons passed after implementation.
3. Three tests failed for missing init and check behavior, then passed with native rules and both Xcode formats.
4. Two failures covered report imports and enabled tools. Controlled executables and report fixtures then passed. A live two-file check returned one warning from each pinned tool.
5. Watch initially emitted no ready event. The debounce and stale deep result test passed with notify. The restricted environment needed a polling fallback.
6. Selector matching and missing-tool identification failed initially. The multiline SwiftUI example already passed using the general chain analyzer. All three passed together after changes.
7. The benchmark first failed with no release executable. After the build the first SwiftLint maximum reached 943.58 ms, failing the 500 ms cap. An unchanged rerun reached 106.73 ms. No samples were removed or thresholds changed.
8. Formatting, Clippy, relative imports and a sentinel in an exported constant failed early checks. Further failing cases covered incremental lint scope, Go vet stderr, report commands, self-diagnostics, quoted Xcode settings, dependency churn and compiler errors. The final checks above passed.

## Final release benchmark

`python3 bench/run.py` exited 0. Each series used 21 launches in a 50-file project. Units are milliseconds.

| Operation | Median | p95 | Max |
|---|---:|---:|---:|
| Cached fresh process scan | 4.96 | 5.86 | 5.99 |
| Native changed file | 5.10 | 6.02 | 6.03 |
| Cached outline | 4.82 | 5.64 | 5.66 |
| Cached refs | 4.92 | 5.61 | 5.68 |
| SwiftLint fast check | 102.45 | 108.65 | 174.96 |
| Biome fast check | 37.79 | 41.53 | 95.06 |

The native p95 target is below 100 ms and maximum below 250 ms. External checks must stay below 500 ms and cached launch below 1 second. The earlier SwiftLint outlier remains a cold-start risk. No live Xcode build or Markuplint installation was tested. Deep scheduling used a controlled compiler process. Determinism was checked with different worker environment settings. The native analyzer is single-threaded.
