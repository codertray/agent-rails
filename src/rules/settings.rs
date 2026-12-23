use super::*;
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub profile: Option<String>,
    pub languages: Option<Vec<String>>,
    #[serde(default)]
    pub(super) rules: Settings,
    swift: Option<Settings>,
    javascript: Option<Settings>,
    typescript: Option<Settings>,
    html: Option<Settings>,
    go: Option<Settings>,
    rust: Option<Settings>,
    #[serde(default)]
    pub linters: BTreeMap<String, bool>,
    #[serde(default)]
    pub trust: bool,
    #[serde(default)]
    pub xcodebuild: adapters::xcode::Options,
}

macro_rules! options {
    ($name:ident $(,$field:ident:$ty:ty)*)=>{
        #[derive(Default,Deserialize)]
        #[serde(deny_unknown_fields)]
        pub(super) struct $name {
            pub enabled:Option<bool>,
            $(pub $field:Option<$ty>,)*
        }
    }
}
options!(Toggle);
options!(Lines,max_lines:usize);
options!(Length,max_length:usize);
options!(Suffix,suffixes:Vec<String>);
options!(Privacy,terms:Vec<String>);
options!(ScopePaths,allowed_paths:Vec<String>);
options!(Copies,min_lines:usize);
options!(Comments,keep_license:bool,keep_directives:bool,keep_docs:bool);
options!(Secrets,min_length:usize);

// Project policy also applies to files outside the selected source languages.
// Language checks need a parsed, in-scope source file.
macro_rules! register {
    ($($name:ident: $ty:ident = $default:literal, $scope:ident;)+) => {
        #[derive(Default, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub(super) struct Settings {
            pub max_file_lines: Option<Lines>,
            pub max_identifier_length: Option<Length>,
            pub banned_slop_suffixes: Option<Suffix>,
            pub xcode_settings: Option<Toggle>,
            pub sibling_folders: Option<Toggle>,
            pub private_data: Option<Privacy>,
            pub duplicate_code: Option<Copies>,
            pub html_accessibility: Option<Toggle>,
            $(pub $name: Option<$ty>,)+
        }

        impl Config {
            pub(super) fn inspect(&self, input: &Input, findings: &mut Findings) -> Result<()> {
                let local = self.local(&input.file.language);
                $(
                    let options = local.and_then(|s| s.$name.as_ref()).or(self.rules.$name.as_ref());
                    if input.$scope() && options.and_then(|o| o.enabled).unwrap_or($default) {
                        findings.rule = stringify!($name);
                        $name::inspect(input, findings, options.unwrap_or(&$ty::default()))?;
                    }
                )+
                Ok(())
            }
        }
    };
}
register! {
    suppressions: Toggle = true, code;
    lint_settings: Toggle = true, project;
    test_tampering: Toggle = true, project;
    ci_failures: Toggle = true, project;
    out_of_scope: ScopePaths = true, project;
    dependency_changes: Toggle = true, project;
    undeclared_dependencies: Toggle = true, code;
    hardcoded_secrets: Secrets = true, project;
    comments: Comments = false, code;
    todo_comments: Toggle = true, code;
    fixme_comments: Toggle = true, code;
    swiftui_accessibility: Toggle = true, code;
    swallowed_errors: Toggle = true, code;
    insecure_patterns: Toggle = true, code;
    stubs: Toggle = true, code;
    debug_output: Toggle = false, code;
    astro_client_only: Toggle = true, code;
    next_async_client: Toggle = true, code;
    react_keys: Toggle = true, code;
    astro_alt: Toggle = true, code;
    astro_html: Toggle = true, code;
    react_hooks: Toggle = true, code;
    react_labels: Toggle = true, code;
    next_image: Toggle = true, code;
    next_alt: Toggle = true, code;
}

impl Config {
    pub(super) fn local(&self, lang: &str) -> Option<&Settings> {
        match lang {
            "swift" => self.swift.as_ref(),
            "javascript" => self.javascript.as_ref(),
            "typescript" => self.typescript.as_ref(),
            "html" | "astro" => self.html.as_ref(),
            "go" => self.go.as_ref(),
            "rust" => self.rust.as_ref(),
            _ => None,
        }
    }
    pub(super) fn validate(&self) -> Result<()> {
        for s in std::iter::once(&self.rules).chain(LANGS.iter().filter_map(|l| self.local(l))) {
            ensure!(s.duplicate_code.as_ref().and_then(|o| o.min_lines) != Some(0));
            ensure!(s.hardcoded_secrets.as_ref().and_then(|o| o.min_length) != Some(0));
            if let Some(paths) = s
                .out_of_scope
                .as_ref()
                .and_then(|o| o.allowed_paths.as_ref())
            {
                for p in paths {
                    ensure!(
                        !p.is_empty()
                            && !Path::new(p).is_absolute()
                            && !p.split('/').any(|v| v == "..")
                    );
                }
            }
        }
        Ok(())
    }
}
