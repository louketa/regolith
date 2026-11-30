//! Ajustes de voz dos mods do Claude Code (`orbit/claude-mods`), para a aba CRIAR do TUI e da GUI.
//! O padrão vem do arquivo do próprio mod; o que o usuário muda vai para `configuracoes/<arquivo>.json`, só com o que
//! difere do padrão, que é o formato que os mods já leem.

use crate::confedit::{Field, FieldKind};
use anyhow::{Context, bail};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// Um campo do formulário: de qual arquivo e chave ele vem.
struct Source {
    field: &'static str,
    file: &'static str,
    key: &'static str,
}

/// O arquivo de ajustes e onde fica o padrão dele, a partir da pasta de skills do Claude.
const FILES: [(&str, &str); 3] = [
    ("voz.json", "voz/voz.json"),
    ("ditado.json", "ditado/ditado.json"),
    ("ouvido.json", "ditado/ouvido/ouvido.json"),
];

const fn s(field: &'static str, file: &'static str, key: &'static str) -> Source {
    Source { field, file, key }
}

const fn f(key: &'static str, label: &'static str, kind: FieldKind, help: &'static str) -> Field {
    Field {
        key,
        label,
        kind,
        help,
        required: false,
    }
}

use FieldKind::{Choice, List, Long, Number, Text};

pub const SETTINGS_FIELDS: &[Field] = &[
    f(
        "voz",
        "Voz das respostas",
        Choice(&[
            "pt_BR-faber-medium",
            "pt_BR-cadu-medium",
            "pt_BR-jeff-medium",
        ]),
        "as outras precisam de scripts/piper-setup.sh <voz>",
    ),
    f(
        "ritmo",
        "Ritmo da fala",
        Number,
        "menor que 1 fala mais rápido",
    ),
    f(
        "ler_direto",
        "Ler sem resumir (letras)",
        Number,
        "resposta até este tamanho é lida como está",
    ),
    f("modelo_resumo", "Modelo do resumo", Text, "ex.: haiku"),
    f(
        "instrucao",
        "Como resumir",
        Long,
        "o pedido feito ao modelo",
    ),
    f(
        "espera",
        "Espera do comando no /voice (s)",
        Number,
        "caixa parada por este tempo antes de apagar, mover etc.",
    ),
    f(
        "anotar",
        "Frase que anota",
        Text,
        "abre uma nota no Bloco de Notas, sem gastar token",
    ),
    f(
        "pasta_notas",
        "Pasta das notas",
        Text,
        "vazio = Documentos/Notas de voz (PC pessoal)",
    ),
    f(
        "gravar",
        "Palavra que começa a gravar",
        Text,
        "microfone na placa (PC pessoal)",
    ),
    f(
        "enviar",
        "Palavra que envia",
        Text,
        "microfone na placa (PC pessoal)",
    ),
    f(
        "pausa",
        "Pausa que fecha a frase (s)",
        Number,
        "microfone na placa: é quando o comando age",
    ),
    f(
        "silencio",
        "Desligar o microfone após (s)",
        Number,
        "silêncio, dentro do Claude",
    ),
    f(
        "limiar",
        "Sensibilidade do microfone",
        Number,
        "volume mínimo; menor pega fala mais baixa",
    ),
    f(
        "modelo_ouvido",
        "Modelo de transcrição",
        Text,
        "ex.: large-v3-turbo",
    ),
    f(
        "exemplo",
        "Frase de exemplo",
        Long,
        "no seu jeito de falar, com os seus termos: ajuda a acertar",
    ),
];

const SETTINGS: &[Source] = &[
    s("voz", "voz.json", "voz"),
    s("ritmo", "voz.json", "ritmo"),
    s("ler_direto", "voz.json", "lerDireto"),
    s("modelo_resumo", "voz.json", "modelo"),
    s("instrucao", "voz.json", "instrucao"),
    s("espera", "ditado.json", "espera"),
    s("anotar", "ouvido.json", "anotar"),
    s("pasta_notas", "ouvido.json", "pastaNotas"),
    s("gravar", "ouvido.json", "gravar"),
    s("enviar", "ouvido.json", "enviar"),
    s("pausa", "ouvido.json", "silencioFimDaFrase"),
    s("silencio", "ouvido.json", "silencioNoClaude"),
    s("limiar", "ouvido.json", "limiar"),
    s("modelo_ouvido", "ouvido.json", "modelo"),
    s("exemplo", "ouvido.json", "exemplo"),
];

const fn words(key: &'static str, label: &'static str) -> Field {
    f(key, label, List, "uma forma de falar por linha")
}

pub const WORDS_FIELDS: &[Field] = &[
    words("topico", "Abrir tópico (+ número)"),
    words("subtopico", "Abrir subtópico (+ letra)"),
    words("quebra", "Quebrar a linha"),
    words("apagarPalavra", "Apagar palavra"),
    words("apagarLinha", "Apagar linha"),
    words("apagarTudo", "Apagar tudo"),
    words("desfazer", "Desfazer"),
    words("inicio", "Cursor no começo"),
    words("fim", "Cursor no fim"),
    words("esquerda", "Cursor à esquerda"),
    words("direita", "Cursor à direita"),
    words("virgula", "Vírgula"),
    words("interrogacao", "Interrogação"),
    words("exclamacao", "Exclamação"),
    words("aspas", "Entre aspas"),
    words("parenteses", "Entre parênteses"),
    words("colchetes", "Entre colchetes"),
    words("destaque", "Destacado (crase)"),
    words("artigos", "Artigos (vira só assunto)"),
];

/// Interruptor "microfone sempre ligado". As marcas ficam em `~/.config/regolith`, onde o `ouvido.sh` e o mod leem,
/// e não em `configuracoes/`. `None` = máquina sem o motor na placa (sem `ouvido.on`): a opção nem aparece.
pub fn mic(home: &Path) -> Option<bool> {
    let dir = paths::config_dir(home);
    dir.join("ouvido.on")
        .exists()
        .then(|| dir.join("ouvido.sempre").exists())
}

pub fn set_mic(home: &Path, on: bool) -> anyhow::Result<()> {
    if mic(home).is_none() {
        bail!("o microfone na placa não está instalado nesta máquina");
    }
    let file = paths::config_dir(home).join("ouvido.sempre");
    if on {
        std::fs::write(&file, "").context("ligando o microfone")?;
    } else if file.exists() {
        std::fs::remove_file(&file).context("desligando o microfone")?;
    }
    Ok(())
}

/// O item único de cada tipo.
pub fn item(kind: &str) -> (&'static str, &'static str) {
    if kind == "voz" {
        ("ajustes", "Ajustes de voz")
    } else {
        ("palavras", "Palavras reservadas")
    }
}

fn sources(kind: &str) -> Vec<(&'static str, &'static str, &'static str, FieldKind)> {
    if kind == "voz" {
        SETTINGS
            .iter()
            .zip(SETTINGS_FIELDS)
            .map(|(s, f)| (s.field, s.file, s.key, f.kind))
            .collect()
    } else {
        // as listas usam o próprio nome da chave no ditado.json
        WORDS_FIELDS
            .iter()
            .map(|f| (f.key, "ditado.json", f.key, f.kind))
            .collect()
    }
}

fn read_json(path: &Path) -> anyhow::Result<Map<String, Value>> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|_| anyhow::anyhow!("{} não é um JSON válido", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e).with_context(|| format!("lendo {}", path.display())),
    }
}

/// O arquivo do usuário, no caminho exato que os mods leem (mesmo antes de a pasta existir).
fn mine_file(home: &Path, file: &str) -> PathBuf {
    paths::config_dir(home).join("configuracoes").join(file)
}

fn default_file(home: &Path, file: &str) -> anyhow::Result<PathBuf> {
    let relative = FILES
        .iter()
        .find(|f| f.0 == file)
        .context("arquivo de voz desconhecido")?
        .1;
    let path = home.join(".claude/skills").join(relative);
    if !path.is_file() {
        bail!("os mods de voz não estão instalados (rode scripts/restore.sh)");
    }
    Ok(path)
}

/// Os valores que valem agora: o padrão do mod com o do usuário por cima.
pub fn get(home: &Path, kind: &str) -> anyhow::Result<Map<String, Value>> {
    let mut out = Map::new();
    for (field, file, key, _) in sources(kind) {
        let mine = read_json(&mine_file(home, file))?;
        let own = read_json(&default_file(home, file)?)?;
        if let Some(v) = mine.get(key).or_else(|| own.get(key)) {
            out.insert(field.into(), v.clone());
        }
    }
    Ok(out)
}

/// Valor do formulário no tipo do arquivo; `None` = vazio (volta ao padrão).
fn parse(label: &str, kind: FieldKind, v: &Value) -> anyhow::Result<Option<Value>> {
    let text = v
        .as_str()
        .map_or_else(|| v.to_string(), String::from)
        .trim()
        .to_string();
    if v.is_null() || (!v.is_array() && text.is_empty()) {
        return Ok(None);
    }
    Ok(Some(match kind {
        List => {
            let lines: Vec<String> = match v {
                Value::Array(a) => a
                    .iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect(),
                _ => text.lines().map(String::from).collect(),
            };
            let lines: Vec<String> = lines
                .iter()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() {
                return Ok(None);
            }
            json!(lines)
        }
        Number => {
            let n: f64 = text
                .replace(',', ".")
                .parse()
                .ok()
                .filter(|n: &f64| n.is_finite() && *n >= 0.0)
                .with_context(|| format!("{label}: número inválido"))?;
            // inteiro continua inteiro no arquivo
            if n.fract() == 0.0 {
                json!(n as u64)
            } else {
                json!(n)
            }
        }
        Choice(options) => {
            if !options.contains(&text.as_str()) {
                bail!("{label}: escolha {}", options.join(", "));
            }
            json!(text)
        }
        _ => json!(text),
    }))
}

fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < f64::EPSILON,
        _ => a == b,
    }
}

/// Grava só o que difere do padrão; chaves que o formulário não conhece ficam como estão.
pub fn save(home: &Path, kind: &str, values: &Map<String, Value>) -> anyhow::Result<()> {
    let fields = if kind == "voz" {
        SETTINGS_FIELDS
    } else {
        WORDS_FIELDS
    };
    // valida tudo antes de gravar qualquer arquivo
    let mut changes = Vec::new();
    for (field, file, key, field_kind) in sources(kind) {
        let label = fields
            .iter()
            .find(|f| f.key == field)
            .map_or(field, |f| f.label);
        let new = parse(label, field_kind, values.get(field).unwrap_or(&Value::Null))?;
        changes.push((file, key, new));
    }
    for (file, _) in FILES {
        let target = mine_file(home, file);
        let before = read_json(&target)?;
        let mut mine = before.clone();
        for (_, key, new) in changes.iter().filter(|c| c.0 == file) {
            let own = read_json(&default_file(home, file)?)?;
            match new {
                Some(v) if !own.get(*key).is_some_and(|d| same(d, v)) => {
                    mine.insert((*key).into(), v.clone());
                }
                _ => {
                    mine.remove(*key);
                }
            }
        }
        if mine != before {
            let text = serde_json::to_string_pretty(&mine)? + "\n";
            crate::confedit::write(&target, &text)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("regolith-voz-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (file, relative) in FILES {
            let path = d.join(".claude/skills").join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = match file {
                "voz.json" => r#"{"voz":"pt_BR-faber-medium","ritmo":0.9,"lerDireto":220}"#,
                "ditado.json" => r#"{"apagarTudo":["delete all"],"espera":5}"#,
                _ => r#"{"gravar":"record","limiar":0.012}"#,
            };
            std::fs::write(path, text).unwrap();
        }
        d
    }

    fn mine(home: &Path, file: &str) -> Map<String, Value> {
        read_json(&mine_file(home, file)).unwrap()
    }

    #[test]
    fn the_microphone_switch_only_exists_where_the_engine_was_installed() {
        let dir = home("microfone");
        assert_eq!(mic(&dir), None);
        assert!(set_mic(&dir, true).is_err());
        // layout de uma máquina instalada: `configuracoes/` existe e a marca fica um nível acima
        let config = paths::config_dir(&dir);
        std::fs::create_dir_all(config.join("configuracoes")).unwrap();
        std::fs::write(config.join("ouvido.on"), "").unwrap();
        assert_eq!(mic(&dir), Some(false));
        set_mic(&dir, true).unwrap();
        assert_eq!(mic(&dir), Some(true));
        set_mic(&dir, false).unwrap();
        assert_eq!(mic(&dir), Some(false));
    }

    #[test]
    fn only_what_differs_from_the_default_is_written() {
        let home = home("ajustes");
        let mut values = get(&home, "voz").unwrap();
        assert_eq!(values["gravar"], json!("record"));
        save(&home, "voz", &values).unwrap();
        assert!(!mine_file(&home, "voz.json").exists());

        values.insert("ritmo".into(), json!("1,2"));
        values.insert("gravar".into(), json!("gravar"));
        save(&home, "voz", &values).unwrap();
        assert_eq!(
            mine(&home, "voz.json"),
            json!({"ritmo": 1.2}).as_object().unwrap().clone()
        );
        assert_eq!(mine(&home, "ouvido.json")["gravar"], json!("gravar"));
        assert_eq!(get(&home, "voz").unwrap()["ritmo"], json!(1.2));

        values.insert("ritmo".into(), json!(""));
        save(&home, "voz", &values).unwrap();
        assert!(mine(&home, "voz.json").is_empty());
    }

    #[test]
    fn word_lists_keep_unknown_keys_and_bad_numbers_write_nothing() {
        let home = home("palavras");
        let file = mine_file(&home, "ditado.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"espera":2}"#).unwrap();
        let mut words = get(&home, "palavras").unwrap();
        words.insert("apagarTudo".into(), json!("delete all\nlimpa tudo\n"));
        save(&home, "palavras", &words).unwrap();
        assert_eq!(
            mine(&home, "ditado.json")["apagarTudo"],
            json!(["delete all", "limpa tudo"])
        );
        assert_eq!(mine(&home, "ditado.json")["espera"], json!(2));

        let mut values = get(&home, "voz").unwrap();
        values.insert("gravar".into(), json!("outra"));
        values.insert("limiar".into(), json!("alto"));
        assert!(save(&home, "voz", &values).is_err());
        assert!(!mine_file(&home, "ouvido.json").exists());
    }
}
