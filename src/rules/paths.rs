pub(crate) fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
pub(crate) fn lock(path: &str) -> bool {
    matches!(
        base(path),
        "Cargo.lock"
            | "package-lock.json"
            | "pnpm-lock.yaml"
            | "yarn.lock"
            | "npm-shrinkwrap.json"
            | "go.sum"
            | "Package.resolved"
            | "bun.lock"
            | "bun.lockb"
            | "Podfile.lock"
            | "poetry.lock"
            | "uv.lock"
            | "composer.lock"
            | "Gemfile.lock"
    )
}
pub(crate) fn manifest(path: &str) -> bool {
    matches!(
        base(path),
        "package.json"
            | "Cargo.toml"
            | "go.mod"
            | "Package.swift"
            | "Podfile"
            | "pyproject.toml"
            | "requirements.txt"
            | "composer.json"
            | "Gemfile"
    )
}
pub(crate) fn ci(path: &str) -> bool {
    path.starts_with(".github/workflows/")
        || path.starts_with(".circleci/")
        || matches!(
            base(path),
            ".gitlab-ci.yml" | "Jenkinsfile" | "azure-pipelines.yml" | ".travis.yml"
        )
}
pub(crate) fn lint(path: &str) -> bool {
    let name = base(path);
    [
        "biome.",
        "eslint.config.",
        ".eslintrc",
        ".swiftlint",
        ".markuplint",
        "markuplint.config.",
        "tsconfig",
        ".golangci",
        "clippy.toml",
        ".clippy.toml",
        "agent-rails.toml",
    ]
    .iter()
    .any(|s| name.starts_with(s))
}
pub(crate) fn test(path: &str) -> bool {
    let lower = path.to_lowercase();
    let name = base(&lower);
    lower.split('/').any(|p| {
        matches!(p, "tests" | "test" | "__tests__" | "spec" | "specs") || p.ends_with("tests")
    }) || (name.starts_with("test_") && name.ends_with(".py"))
        || [
            ".test.",
            ".spec.",
            "_test.",
            "tests.swift",
            "test.swift",
            "_spec.",
        ]
        .iter()
        .any(|x| name.contains(x))
}
pub(crate) fn framework(path: &str) -> bool {
    matches!(
        path.rsplit('.').next(),
        Some("mdx" | "vue" | "svelte" | "astro" | "mdoc" | "marko")
    )
}
