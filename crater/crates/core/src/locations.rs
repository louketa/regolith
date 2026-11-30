//! Estados e municípios do Brasil, pela API pública do IBGE. A resposta fica em cache: a lista quase nunca muda,
//! então só a primeira consulta de cada estado depende da internet.

use anyhow::{Context, bail};
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

const BASE: &str = "https://servicodados.ibge.gov.br/api/v1/localidades/estados";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub uf: String,
    pub name: String,
}

fn parse(text: &str) -> anyhow::Result<Vec<(String, String)>> {
    let list: Vec<Value> = serde_json::from_str(text).context("resposta do IBGE inválida")?;
    let field = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let out: Vec<(String, String)> = list
        .iter()
        .map(|v| (field(v, "sigla"), field(v, "nome")))
        .collect();
    if out.is_empty() {
        bail!("o IBGE devolveu uma lista vazia");
    }
    Ok(out)
}

/// O corpo de `url`, do cache `file` ou da rede (o que veio da rede só é guardado se fizer sentido).
fn cached(home: &Path, file: &str, url: &str) -> anyhow::Result<Vec<(String, String)>> {
    let path = paths::cache_dir(home).join(file);
    if let Ok(list) = std::fs::read_to_string(&path)
        .context("sem cache")
        .and_then(|t| parse(&t))
    {
        return Ok(list);
    }
    let out = Command::new("curl")
        .args(["-sf", "--compressed", "--max-time", "10", url])
        .stdin(Stdio::null())
        .output()
        .context("rodando o curl")?;
    if !out.status.success() {
        bail!("o IBGE não respondeu (sem internet?)");
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let list = parse(&text)?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, text.as_bytes());
    Ok(list)
}

pub fn states(home: &Path) -> anyhow::Result<Vec<State>> {
    let list = cached(home, "ibge-estados.json", &format!("{BASE}?orderBy=nome"))?;
    Ok(list
        .into_iter()
        .map(|(uf, name)| State { uf, name })
        .collect())
}

/// Municípios de um estado, em ordem alfabética.
pub fn cities(home: &Path, uf: &str) -> anyhow::Result<Vec<String>> {
    // a sigla entra no endereço e no nome do arquivo
    if uf.len() != 2 || !uf.chars().all(|c| c.is_ascii_uppercase()) {
        bail!("estado inválido");
    }
    let url = format!("{BASE}/{uf}/municipios?orderBy=nome");
    let list = cached(home, &format!("ibge-{uf}.json"), &url)?;
    Ok(list.into_iter().map(|(_, name)| name).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_cache_and_rejects_a_bad_state() {
        let home = std::env::temp_dir().join(format!("regolith-ibge-{}", std::process::id()));
        let cache = paths::cache_dir(&home);
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(
            cache.join("ibge-SP.json"),
            r#"[{"id":1,"nome":"Adamantina"}]"#,
        )
        .unwrap();
        assert_eq!(cities(&home, "SP").unwrap(), ["Adamantina"]);
        assert!(cities(&home, "../x").is_err());
        assert!(parse("[]").is_err());
    }
}
