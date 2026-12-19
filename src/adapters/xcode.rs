use super::*;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Options {
    scheme: Option<String>,
    configuration: Option<String>,
    destination: Option<String>,
}

impl Options {
    pub(crate) fn validate(&self) -> Result<()> {
        for value in [&self.scheme, &self.configuration, &self.destination]
            .into_iter()
            .flatten()
        {
            ensure!(
                !value.trim().is_empty()
                    && !value.starts_with('-')
                    && !value.contains(['\n', '\r', '\0'])
            );
        }
        Ok(())
    }
    pub(super) fn args(&self, root: &Path) -> Result<Vec<String>> {
        self.validate()?;
        let mut projects = vec![];
        for entry in fs::read_dir(root)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "xcodeproj") && path.is_dir() {
                projects.push(path)
            }
        }
        ensure!(projects.len() <= 1, "Ambiguous project root");
        let mut args = Vec::new();
        let mut scheme = self.scheme.clone();
        if let Some(project) = projects.first() {
            let name = project
                .file_name()
                .and_then(|n| n.to_str())
                .context("project")?;
            args.extend(["-project".into(), name.into()]);
            if scheme.is_none() {
                let stem = project
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .context("scheme")?;
                ensure!(
                    project
                        .join("xcshareddata/xcschemes")
                        .join(format!("{stem}.xcscheme"))
                        .is_file(),
                    "Specify an Xcode scheme"
                );
                scheme = Some(stem.into());
            }
        }
        if let Some(s) = scheme {
            args.extend(["-scheme".into(), s]);
        } else {
            ensure!(self.destination.is_none());
        }
        args.extend([
            "-configuration".into(),
            self.configuration.clone().unwrap_or_else(|| "Debug".into()),
        ]);
        if let Some(dest) = &self.destination {
            args.extend(["-destination".into(), dest.clone()]);
        }
        args.push("build".into());
        Ok(args)
    }
}
