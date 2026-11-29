//! Projects: folders holding `services.toml` and `tabs/`. Bare `hub` loads all of them.

use dynamic::{LoadError, Manifest};
use services::Service;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
pub struct Loaded {
    pub services: Vec<Arc<Service>>,
    /// (project, manifest); the project prefixes the tab title.
    pub manifests: Vec<(String, Result<Manifest, LoadError>)>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')
}

/// Project names found under `dir`, sorted. A missing directory means none.
pub fn list(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| valid_name(n))
        .collect();
    names.sort();
    names
}

impl Loaded {
    /// Adds one registry (`services.toml`, optional) and one tabs folder under a project label.
    pub fn add(
        &mut self,
        project: &str,
        config: Option<&Path>,
        tabs: &Path,
        root: &Path,
        log_dir: &Path,
    ) -> anyhow::Result<()> {
        if let Some(config) = config {
            self.services
                .extend(services::load_project(project, config, root, log_dir)?);
        }
        self.manifests.extend(
            dynamic::load_dir(tabs)
                .into_iter()
                .map(|m| (project.to_string(), m)),
        );
        Ok(())
    }

    pub fn add_project(
        &mut self,
        projects_dir: &Path,
        name: &str,
        root: &Path,
        log_dir: &Path,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(valid_name(name), "nome de projeto inválido: {name}");
        let dir: PathBuf = projects_dir.join(name);
        anyhow::ensure!(
            dir.is_dir(),
            "projeto '{name}' não encontrado em {}",
            projects_dir.display()
        );
        let config = dir.join("services.toml");
        self.add(
            name,
            config.exists().then_some(config.as_path()),
            &dir.join("tabs"),
            root,
            log_dir,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crater-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn project(base: &Path, name: &str, service: &str) {
        let dir = base.join(name);
        std::fs::create_dir_all(dir.join("tabs")).unwrap();
        std::fs::write(
            dir.join("services.toml"),
            format!("[{service}]\nname = \"{service}\"\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("tabs/10-x.toml"),
            "name = \"X\"\nsource = \"true\"\n",
        )
        .unwrap();
    }

    #[test]
    fn lists_sorted_and_skips_hidden_and_files() {
        let base = tmp("list");
        project(&base, "shopee", "a");
        project(&base, "acme", "b");
        std::fs::create_dir_all(base.join(".git")).unwrap();
        std::fs::write(base.join("notes.txt"), "x").unwrap();
        assert_eq!(list(&base), ["acme", "shopee"]);
        assert!(list(&base.join("missing")).is_empty());
    }

    #[test]
    fn loads_projects_with_their_labels() {
        let base = tmp("load");
        project(&base, "acme", "back");
        project(&base, "shopee", "web");
        let mut loaded = Loaded::default();
        for name in list(&base) {
            loaded
                .add_project(&base, &name, &base, &base.join("logs"))
                .unwrap();
        }
        let tags: Vec<_> = loaded
            .services
            .iter()
            .map(|s| (s.project().to_string(), s.id().to_string()))
            .collect();
        assert_eq!(
            tags,
            [
                ("acme".into(), "back".into()),
                ("shopee".into(), "web".into())
            ]
        );
        assert_eq!(
            loaded
                .manifests
                .iter()
                .map(|(p, _)| p.as_str())
                .collect::<Vec<_>>(),
            ["acme", "shopee"]
        );
    }

    #[test]
    fn rejects_bad_or_unknown_project() {
        let base = tmp("bad");
        let mut loaded = Loaded::default();
        assert!(loaded.add_project(&base, "../etc", &base, &base).is_err());
        assert!(loaded.add_project(&base, "nope", &base, &base).is_err());
    }
}
