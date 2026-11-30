//! Grupos de sistemas (produtos: o que junta, por exemplo, o `acme` local e o de produção). O cadastro e a ordem
//! ficam no `grupos.toml`; um grupo que só aparece nos sistemas entra no fim, em ordem alfabética.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default)]
#[serde(default)]
struct File {
    grupo: Vec<Entry>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Entry {
    nome: String,
}

pub fn path(home: &Path) -> PathBuf {
    paths::conf_file(home, "grupos.toml")
}

/// Os nomes cadastrados, na ordem escolhida.
pub fn registered(home: &Path) -> Vec<String> {
    std::fs::read_to_string(path(home))
        .ok()
        .and_then(|t| toml::from_str::<File>(&t).ok())
        .unwrap_or_default()
        .grupo
        .into_iter()
        .map(|g| g.nome)
        .filter(|n| !n.is_empty())
        .collect()
}
