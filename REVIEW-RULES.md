# Project review rules

Run `agent-rails check . --json` for the fast checks. Use `--profile strict` to promote native warnings to errors. The report gives locations and fixed messages, never matched text. `--lane all` adds enabled deep tools. These new rules do not run in a deep-only pass.

## Defaults

The original file length, identifier length, suffix and Xcode checks remain enabled. Each new ID below accepts `enabled` under `[rules.ID]`. The first group is **on by default**.

| Rule | What causes a finding |
|---|---|
| `suppressions` | New diagnostic suppression comments and Rust allow attributes. Covers ESLint, Biome, TypeScript, SwiftLint, Go, Markuplint, and standalone Python noqa comments. |
| `lint_settings` | New off or zero levels, selected type-checking relaxations, removed strict flags and error-to-warning changes. |
| `test_tampering` | Deleted tests, missing test names, fewer assertions, emptied test files or added skip markers. |
| `ci_failures` | New failure bypasses in recognized CI configuration, including continue-on-error, shell fallback to success, and successful empty test runs. |
| `out_of_scope` | Edits to CI, lint settings or lockfiles, plus files outside optional project-relative `allowed_paths`. Entries are whole path prefixes, not globs. |
| `dependency_changes` | Changed dependency manifests and lockfiles. Lockfiles can also trigger `out_of_scope`. |
| `undeclared_dependencies` | New static imports missing from local dependency metadata. Covers Node packages, Go modules, Cargo crates and Swift packages. |
| `hardcoded_secrets` | Known credential formats, private key headers, literal credential assignments and tracked environment files. `min_length` defaults to 12 bytes for generic assignments. Example and template filenames are exempt from the file check. |
| `swiftui_accessibility` | Unlabeled images, icon-only buttons without a name and tap gestures on apparent non-controls. |
| `swallowed_errors` | Empty or dismissive catch bodies, optional Swift tries, discarded Go error positions, success after Go error checks and Rust discard bindings for calls. |
| `insecure_patterns` | Direct string construction at common query and command sinks, weak hashes in credential contexts and selected TLS or transport exceptions. |
| `stubs` | Rust placeholder macros, unimplemented Swift fatal errors and functions with a single placeholder return. |
| `todo_comments`, `fixme_comments` | Each task marker has its own switch independent of general comments and suppressions. |
| `astro_alt`, `astro_html`, `astro_client_only` | Missing image alternatives, dynamic raw HTML and missing client renderer hints. |
| `next_image`, `next_alt`, `next_async_client` | Plain images outside picture elements, missing alternatives and async components in client modules. |
| `react_hooks`, `react_keys`, `react_labels` | Hooks under conditional execution, JSX returned by map without keys and form controls with no apparent label. |

The following checks are **off by default**.

| Rule | When to enable |
|---|---|
| `private_data` | Discover local paths, host names and private references. Optional `terms` adds literal case-insensitive names. Prefer Git-local settings or a CI secret for sensitive terms. |
| `sibling_folders` | Include neighboring directory names in the privacy scan. This opts into privacy discovery unless explicitly disabled. No neighboring files are read. |
| `duplicate_code` | Compare whole tree-sitter blocks across files in the same language. The minimum inclusive span `min_lines` defaults to 10. Whitespace and comments are ignored, identifiers use first-occurrence slots, and operators and literal values are retained. |
| `debug_output` | Flag common printing functions, console logging, breakpoints and debug macros outside recognized test files and functions. CLI programs often intentionally print. |
| `comments` | Review ordinary comments. `keep_license`, `keep_directives` and `keep_docs` each default to true. Disable one to include that category. |
| `html_accessibility` | Run both pinned local adapters in addition to any ordinary linter jobs. Uses the [Biome accessibility group](https://biomejs.dev/linter/rules/use-alt-text/html/) and [Markuplint accessibility preset](https://markuplint.dev/docs/configuration/usecases/accessibility). Missing or incompatible tools fail the check when HTML files are selected. |

## Small configuration example

Only specify differences from the defaults. Set project-wide options such as privacy and scope under `rules`. Per-language rule tables can override file checks.

```toml
[rules.private_data]
enabled = true

[rules.out_of_scope]
allowed_paths = ["src", "tests"]

[rules.duplicate_code]
enabled = true
min_lines = 15

[rules.comments]
enabled = true
keep_docs = true
```

To use the two HTML adapters, install Biome 2.6.11, Markuplint 5.10.0 and Node 24 or newer locally, then set `[rules.html_accessibility]` with `enabled = true`. Ordinary `[linters]` settings remain independent.

## Git and offline behavior

The comparison baseline is local Git HEAD. The checker considers staged and working versions, deleted files and non-ignored untracked additions. The untracked root configuration used to run a review is excluded from scope alerts until tracked. Review is relative to the selected directory. Changes already in HEAD are outside this comparison. Git operations disable lazy fetching. No registry lookups are used.

Without a Git baseline, source-level checks treat suppressions and imports as new. Git-only change checks need a checkout. A tracked environment file is detected through the index. Privacy can also inspect ordinary non-Git projects. The separate release guard uses the same Rust matcher and retains its historical sibling opt-in through the wrapper's default. Native project checks use the TOML toggle alone.

## Framework guidance and limits

- Astro requires alternatives for its image components, warns that raw HTML bypasses escaping, and requires a renderer hint for client-only hydration. See [images](https://docs.astro.build/en/guides/images/), [directives](https://docs.astro.build/en/reference/directives-reference/), and [missing renderer hint](https://docs.astro.build/en/reference/errors/no-client-only-hint/). The checker projects TypeScript frontmatter and HTML markup into separate trees with matching byte offsets. Dynamic template expressions, embedded scripts, component expansion and generated pages are not fully analyzed.
- Next.js recommends optimized images and accessible alternatives. Client components cannot themselves be async functions. See the [ESLint plugin](https://nextjs.org/docs/app/api-reference/config/eslint), [accessibility guide](https://nextjs.org/docs/architecture/accessibility), and [async client guidance](https://nextjs.org/docs/messages/no-async-client-component). Detection uses local Next.js imports, dependencies or config. Rendered route announcements and inherited page titles require application context.
- React recommends stable hook ordering, stable keys for mapped children and labels for form controls. See [hook rules](https://react.dev/reference/eslint-plugin-react-hooks/lints/rules-of-hooks), [list rendering](https://react.dev/learn/rendering-lists), and [accessible input labels](https://react.dev/reference/react-dom/components/input). These checks inspect common syntax, not component behavior or the rendered accessibility tree.

Both `check --json` and `scan --json` list every file unsupported by the structural index in `unsupported`, with a project-relative `path` and dotted `extension`. This includes documentation, configuration files and files without extensions. Astro files also appear in `partial` when checked. The general text and Git checks can still inspect these files.

Review findings are prompts for human review. Import checks use the nearest matching manifest and common lockfile layouts. Missing manifests, SDK names, workspace aliases and dynamic dependencies can limit resolution. Test checks use names and counts, so renames may need review and equal-count assertion replacements may escape detection. The security and error checks use local syntax without data-flow or type inference. The duplicate detector compares full blocks, not arbitrary overlapping subranges.
