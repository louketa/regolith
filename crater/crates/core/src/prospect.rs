//! Prospecção: leads, grupos e log. A busca e o disparo ficam num script externo (`prospect.py`, fora do
//! repositório); aqui só se lê o estado dele e se pede ações. O disparo só abre a conversa: quem envia é a pessoa.

use anyhow::{Context, bail};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `estado` (sigla) e `cidade` que vêm escolhidos, do `prospeccao.toml`. As listas são do IBGE (`locations`).
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Place {
    pub estado: String,
    pub cidade: String,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            estado: "SP".into(),
            cidade: "São Paulo".into(),
        }
    }
}

pub fn place(home: &Path) -> Place {
    std::fs::read_to_string(paths::conf_file(home, "prospeccao.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

/// Nome em `recursos` do `settings.toml` que liga a tela.
pub const FEATURE: &str = "prospeccao";

pub const MODES: [(&str, &str); 3] = [
    ("servicos", "Serviços PJ/freela"),
    ("bairro", "Clientes perto"),
    ("brasil", "Clientes Brasil"),
];
pub const RAMOS: [&str; 6] = ["todos", "alimentacao", "beleza", "pet", "saude", "lojas"];

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Lead {
    pub id: String,
    pub name: String,
    pub mode: String,
    pub kind: String,
    pub phone: String,
    pub email: String,
    pub site: String,
    pub address: String,
    pub map: String,
    pub status: String,
    pub found: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Group {
    pub ids: Vec<String>,
    pub channel: String,
    pub interval: f64,
    pub running: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub leads: Vec<Lead>,
    pub groups: BTreeMap<String, Group>,
}

pub fn script(home: &Path) -> PathBuf {
    paths::config_dir(home).join("prospeccao/prospect.py")
}

/// Pasta de dados: `prospeccao/` ao lado do script real (o caminho configurado pode ser um link).
fn data_dir(home: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(script(home)).ok()?;
    Some(real.parent()?.join("prospeccao"))
}

pub fn load(home: &Path) -> State {
    data_dir(home)
        .and_then(|d| std::fs::read_to_string(d.join("state.json")).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// O mesmo estado em JSON, para a GUI.
pub fn raw(home: &Path) -> serde_json::Value {
    data_dir(home)
        .and_then(|d| std::fs::read_to_string(d.join("state.json")).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({"leads": [], "groups": {}}))
}

/// Últimas `n` linhas do que o bot fez.
pub fn log_tail(home: &Path, n: usize) -> Vec<String> {
    let text = data_dir(home)
        .and_then(|d| std::fs::read_to_string(d.join("bot.log")).ok())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

/// Roda um comando do script. `search` e `run` demoram: seguem soltos (sobrevivem à janela) e contam tudo no log.
pub fn command(home: &Path, args: &[String]) -> anyhow::Result<()> {
    let first = args.first().map(String::as_str).unwrap_or("");
    if !["search", "run", "stop", "status", "group", "delete"].contains(&first) {
        bail!("ação desconhecida: {first}");
    }
    let file = script(home);
    if !file.exists() {
        bail!("falta o script {}", file.display());
    }
    let mut cmd = Command::new("python3");
    cmd.arg(&file)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    if matches!(first, "search" | "run") {
        let mut child = cmd
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .context("python3")?;
        std::thread::spawn(move || child.wait());
        return Ok(());
    }
    let out = cmd.output().context("python3")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", err.lines().last().unwrap_or("o script falhou"));
    }
    Ok(())
}
