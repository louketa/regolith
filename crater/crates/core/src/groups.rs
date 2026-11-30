//! Modos da aba Sistemas (Local, Produção...), lidos de `modos.toml`. Cada modo diz quais sistemas entram nele:
//! `projeto`, `projeto/sistema`, um padrão com um `*` (`*-prod`, `loja*`) ou `*` (o resto).
//! Sem o arquivo (ou com ele quebrado) valem Produção (`*-prod`) e Local (o resto).

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GroupDef {
    pub nome: String,
    #[serde(default)]
    pub sistemas: Vec<String>,
    /// Iniciar/parar pelo painel mini pede confirmação.
    #[serde(default)]
    pub confirmar: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groups(Vec<GroupDef>);

#[derive(Deserialize, Default)]
struct File {
    #[serde(default)]
    modo: Vec<GroupDef>,
}

pub fn path(home: &Path) -> PathBuf {
    paths::conf_file(home, "modos.toml")
}

impl Default for Groups {
    fn default() -> Self {
        let def = |nome: &str, pattern: &str, confirmar| GroupDef {
            nome: nome.into(),
            sistemas: vec![pattern.into()],
            confirmar,
        };
        Groups(vec![
            def("Produção", "*-prod", true),
            def("Local", "*", false),
        ])
    }
}

fn glob(pattern: &str, name: &str) -> bool {
    pattern.split_once('*').is_some_and(|(a, b)| {
        name.len() >= a.len() + b.len() && name.starts_with(a) && name.ends_with(b)
    })
}

impl Groups {
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if file.modo.is_empty() {
            return Ok(Self::default());
        }
        Ok(Groups(file.modo))
    }

    pub fn load(home: &Path) -> Self {
        std::fs::read_to_string(path(home))
            .ok()
            .and_then(|t| Self::parse(&t).ok())
            .unwrap_or_default()
    }

    pub fn list(&self) -> &[GroupDef] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn label(&self, i: usize) -> &str {
        self.0.get(i).map_or("", |g| g.nome.as_str())
    }

    pub fn confirms(&self, i: usize) -> bool {
        self.0.get(i).is_some_and(|g| g.confirmar)
    }

    /// Onde o sistema aparece: o nome exato vence o padrão, o padrão vence o `*`; sem nada, o último grupo.
    pub fn of(&self, project: &str, id: &str) -> usize {
        let full = format!("{project}/{id}");
        let find = |test: &dyn Fn(&str) -> bool| {
            self.0
                .iter()
                .position(|g| g.sistemas.iter().any(|p| test(p)))
        };
        find(&|p| p == full)
            .or_else(|| find(&|p| p == project))
            .or_else(|| find(&|p| p != "*" && glob(p, project)))
            .or_else(|| find(&|p| p == "*"))
            .unwrap_or(self.0.len().saturating_sub(1))
    }

    /// Como `of`, mas o `modo` escrito no próprio sistema vence os padrões.
    pub fn of_mode(&self, project: &str, id: &str, mode: Option<&str>) -> usize {
        mode.and_then(|m| self.0.iter().position(|g| g.nome == m))
            .unwrap_or_else(|| self.of(project, id))
    }

    /// O grupo que recebe o resto (é nele que a tela abre).
    pub fn rest(&self) -> usize {
        self.of("", "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_prod_by_suffix_and_local() {
        let g = Groups::default();
        assert_eq!(
            (g.of("acme-prod", "a"), g.of("acme", "a"), g.of("prod", "a")),
            (0, 1, 1)
        );
        assert_eq!(g.rest(), 1);
    }

    #[test]
    fn exact_beats_pattern_beats_rest() {
        let g = Groups::parse(
            "[[modo]]\nnome=\"Resto\"\nsistemas=[\"*\"]\n[[modo]]\nnome=\"P\"\nsistemas=[\"*-prod\"]\n[[modo]]\nnome=\"X\"\nsistemas=[\"loja\", \"app-prod/web\"]\n",
        )
        .unwrap();
        assert_eq!(g.of("loja", "a"), 2);
        assert_eq!(g.of("app-prod", "web"), 2);
        assert_eq!(g.of("app-prod", "db"), 1);
        assert_eq!(g.of("outro", "a"), 0);
    }

    #[test]
    fn empty_file_is_the_default() {
        assert_eq!(Groups::parse("").unwrap(), Groups::default());
        assert!(Groups::parse("[[modo]]\n").is_err());
    }
}
