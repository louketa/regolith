//! Agente padrão do opencode (`default_agent` em opencode.jsonc). Grava UTF-8 SEM BOM.
//!
//! Um escopo é GLOBAL (fixo, `opencode.jsonc` do perfil Windows) ou um projeto descoberto em
//! `~/repo/<projeto>/opencode.jsonc` (qualquer um que declare agentes). Cada escopo tem seu próprio
//! arquivo — trocar o agente de um nunca toca o arquivo do outro.

use crate::winpath;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const GLOBAL_LABEL: &str = "GLOBAL";
const GLOBAL_AGENTS: [(&str, &str); 2] = [("seguranca", "DEFESA"), ("ataque", "ATAQUE")];

/// Um escopo: rótulo exibido, onde fica o `opencode.jsonc` (`None` = não encontrado) e
/// (id no opencode.jsonc, rótulo) de cada agente.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub label: String,
    pub path: Option<PathBuf>,
    pub agents: Vec<(String, String)>,
}

pub fn global_scope() -> Scope {
    Scope {
        label: GLOBAL_LABEL.to_string(),
        path: winpath::opencode_config(),
        agents: GLOBAL_AGENTS
            .iter()
            .map(|(id, label)| (id.to_string(), label.to_string()))
            .collect(),
    }
}

/// Um escopo por subpasta de `repo_root` com `opencode.jsonc` que declare algum agente, em ordem
/// alfabética pelo nome da pasta. Pastas sem o arquivo, ilegíveis (ex.: permissão) ou sem agentes
/// são ignoradas silenciosamente.
fn project_scopes_in(repo_root: &Path) -> Vec<Scope> {
    let Ok(entries) = fs::read_dir(repo_root) else {
        return Vec::new();
    };
    let mut scopes: Vec<Scope> = entries
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let config = dir.join("opencode.jsonc");
            let text = fs::read_to_string(&config).ok()?;
            let agents = list_agent_ids(&text);
            if agents.is_empty() {
                return None;
            }
            let label = dir.file_name()?.to_string_lossy().to_uppercase();
            let agents = agents.into_iter().map(|id| (id.clone(), id)).collect();
            Some(Scope {
                label,
                path: Some(config),
                agents,
            })
        })
        .collect();
    scopes.sort_by(|a, b| a.label.cmp(&b.label));
    scopes
}

/// GLOBAL + um escopo por projeto em `~/repo/<projeto>/opencode.jsonc` com agentes. Reescaneia o
/// disco a cada chamada (barato: dezenas de pastas, só lê o arquivo das que têm `opencode.jsonc`) —
/// sem cache, pra um projeto novo aparecer sem reiniciar o hub.
pub fn discover_scopes() -> Vec<Scope> {
    let mut scopes = vec![global_scope()];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        scopes.extend(project_scopes_in(&home.join("repo")));
    }
    scopes
}

/// Onde a skill `/local-agent` registra cada chamada (`START`/`OK`/`ERR`), ao lado do `opencode.jsonc`
/// do projeto. `None` pra um escopo sem `path` resolvido (ex.: GLOBAL).
pub fn activity_log_path(scope: &Scope) -> Option<PathBuf> {
    Some(
        scope
            .path
            .as_deref()?
            .parent()?
            .join(".claude/local-agent.log"),
    )
}

/// Entre os projetos descobertos (GLOBAL fica de fora — não é alvo da `/local-agent`), o de maior
/// mtime em `.claude/local-agent.log`, ou seja, quem teve uma chamada mais recente. `None` se nenhum
/// projeto já rodou a skill (arquivo nunca criado). Empate/erro de mtime cai pra ordem alfabética.
pub fn pick_watched(scopes: &[Scope]) -> Option<Scope> {
    let mut candidates: Vec<(SystemTime, &Scope)> = scopes
        .iter()
        .filter(|s| s.label != GLOBAL_LABEL)
        .filter_map(|s| {
            let path = activity_log_path(s)?;
            let mtime = fs::metadata(path).and_then(|m| m.modified()).ok()?;
            Some((mtime, s))
        })
        .collect();
    candidates.sort_by(|(ta, sa), (tb, sb)| tb.cmp(ta).then_with(|| sa.label.cmp(&sb.label)));
    candidates.into_iter().next().map(|(_, s)| s.clone())
}

/// Ids declarados diretamente em `"agent": { "id": { ... }, ... }` (não desce em chaves aninhadas
/// como `permission`/`model` de dentro de cada agente). Sem parser JSON — o arquivo é escrito à mão.
fn list_agent_ids(text: &str) -> Vec<String> {
    let Some(key_at) = text.find("\"agent\"") else {
        return Vec::new();
    };
    let Some(open_rel) = text[key_at..].find('{') else {
        return Vec::new();
    };
    let body_start = key_at + open_rel + 1;
    let mut depth = 1i32;
    let mut body_end = text.len();
    for (i, c) in text[body_start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    body_end = body_start + i;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &text[body_start..body_end];
    let id_re = Regex::new(r#""([A-Za-z0-9_-]+)"\s*:\s*\{"#).unwrap();
    id_re
        .find_iter(body)
        .filter(|m| {
            body[..m.start()].matches('{').count() == body[..m.start()].matches('}').count()
        })
        .map(|m| id_re.captures(m.as_str()).unwrap()[1].to_string())
        .collect()
}

fn field_regex() -> Regex {
    Regex::new(r#""default_agent"\s*:\s*"[^"]+""#).unwrap()
}

pub fn extract_agent(text: &str) -> Option<String> {
    let re = Regex::new(r#""default_agent"\s*:\s*"([^"]+)""#).unwrap();
    re.captures(text).map(|c| c[1].to_string())
}

/// Troca (ou injeta) `default_agent`, preservando o resto do arquivo byte a byte.
pub fn replace_agent(text: &str, agent: &str) -> String {
    let re = field_regex();
    let field = format!("\"default_agent\": \"{agent}\"");
    if re.is_match(text) {
        re.replace(text, field.as_str()).into_owned()
    } else {
        text.replacen('{', &format!("{{\r\n  {field},"), 1)
    }
}

pub fn read_agent(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    extract_agent(&text)
}

pub fn set_agent(path: &Path, agent: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let text = text.trim_start_matches('\u{feff}');
    fs::write(path, replace_agent(text, agent)).map_err(|e| e.to_string())
}

/// `default_agent` atual do escopo (None se não tem config resolvida ou o arquivo não tem o campo).
pub fn read_agent_for(scope: &Scope) -> Option<String> {
    read_agent(scope.path.as_deref()?)
}

/// Troca o `default_agent` do escopo.
pub fn set_agent_for(scope: &Scope, agent: &str) -> Result<(), String> {
    set_agent_for_in(winpath::is_wsl(), scope, agent)
}

fn set_agent_for_in(wsl: bool, scope: &Scope, agent: &str) -> Result<(), String> {
    if !wsl {
        return Err("a troca de agente só existe no WSL - nada foi alterado".into());
    }
    let path = scope
        .path
        .as_deref()
        .ok_or("opencode.jsonc não encontrado")?;
    set_agent(path, agent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_replaces() {
        let t = "{\r\n  \"default_agent\": \"seguranca\",\r\n  \"x\": 1\r\n}";
        assert_eq!(extract_agent(t).as_deref(), Some("seguranca"));
        let n = replace_agent(t, "ataque");
        assert_eq!(extract_agent(&n).as_deref(), Some("ataque"));
        assert!(n.contains("\"x\": 1"));
    }

    #[test]
    fn injects_when_missing() {
        let n = replace_agent("{\n  \"a\": 1\n}", "ataque");
        assert_eq!(extract_agent(&n).as_deref(), Some("ataque"));
        assert!(!n.starts_with('\u{feff}'));
    }

    fn tmp_file(tag: &str, content: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("crater-agent-{tag}-{}.jsonc", std::process::id()));
        fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn read_and_set_agent_roundtrip_by_path() {
        let p = tmp_file(
            "roundtrip",
            "{\r\n  \"default_agent\": \"qa-shopee\",\r\n  \"agent\": {}\r\n}",
        );
        assert_eq!(read_agent(&p).as_deref(), Some("qa-shopee"));
        set_agent(&p, "analista-shopee").unwrap();
        assert_eq!(read_agent(&p).as_deref(), Some("analista-shopee"));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn set_agent_for_only_touches_its_own_scope_file() {
        let global = tmp_file("global", "{\r\n  \"default_agent\": \"ataque\"\r\n}");
        let shopee = tmp_file("shopee", "{\r\n  \"default_agent\": \"qa-shopee\"\r\n}");
        let scope = Scope {
            label: "TESTE".into(),
            path: Some(shopee.clone()),
            agents: vec![("qa-shopee".into(), "QA".into())],
        };
        set_agent_for_in(true, &scope, "analista-shopee").unwrap();
        assert_eq!(read_agent(&global).as_deref(), Some("ataque"));
        assert_eq!(read_agent(&shopee).as_deref(), Some("analista-shopee"));
        let _ = fs::remove_file(&global);
        let _ = fs::remove_file(&shopee);
    }

    #[test]
    fn set_agent_for_outside_wsl_changes_nothing() {
        let file = tmp_file("native", "{\r\n  \"default_agent\": \"ataque\"\r\n}");
        let scope = Scope {
            label: "TESTE".into(),
            path: Some(file.clone()),
            agents: vec![("defesa".into(), "DEFESA".into())],
        };
        assert!(set_agent_for_in(false, &scope, "defesa").is_err());
        assert_eq!(read_agent(&file).as_deref(), Some("ataque"));
        let _ = fs::remove_file(&file);
    }

    #[test]
    fn lists_top_level_agent_ids_only() {
        let t = r#"{
          "default_agent": "a",
          "agent": {
            "analista-shopee": { "mode": "primary", "permission": { "edit": "deny", "write": "deny" } },
            "qa-shopee": { "model": "llamacpp/qwen3-coder", "permission": { "bash": "ask" } }
          }
        }"#;
        assert_eq!(list_agent_ids(t), vec!["analista-shopee", "qa-shopee"]);
    }

    #[test]
    fn lists_no_ids_without_an_agent_key() {
        assert_eq!(
            list_agent_ids(r#"{"default_agent": "a"}"#),
            Vec::<String>::new()
        );
    }

    #[test]
    fn discovers_project_scopes_with_agents_sorted_alphabetically() {
        let root = std::env::temp_dir().join(format!("crater-repo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("zeta")).unwrap();
        fs::create_dir_all(root.join("alpha")).unwrap();
        fs::create_dir_all(root.join("no-agents")).unwrap();
        fs::write(
            root.join("zeta/opencode.jsonc"),
            r#"{"agent": {"qa-zeta": {}}}"#,
        )
        .unwrap();
        fs::write(
            root.join("alpha/opencode.jsonc"),
            r#"{"agent": {"qa-alpha": {}}}"#,
        )
        .unwrap();
        fs::write(root.join("no-agents/opencode.jsonc"), r#"{"agent": {}}"#).unwrap();

        let scopes = project_scopes_in(&root);

        assert_eq!(
            scopes.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            vec!["ALPHA", "ZETA"]
        );
        assert_eq!(
            scopes[0].agents,
            vec![("qa-alpha".to_string(), "qa-alpha".to_string())]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn picks_watched_by_newest_activity_log_mtime() {
        let root = std::env::temp_dir().join(format!("crater-watched-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("older/.claude")).unwrap();
        fs::create_dir_all(root.join("newer/.claude")).unwrap();
        fs::create_dir_all(root.join("never-ran")).unwrap();
        for name in ["older", "newer", "never-ran"] {
            fs::write(
                root.join(name).join("opencode.jsonc"),
                r#"{"agent": {"qa": {}}}"#,
            )
            .unwrap();
        }
        fs::write(root.join("older/.claude/local-agent.log"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(root.join("newer/.claude/local-agent.log"), "x").unwrap();

        let scopes = project_scopes_in(&root);
        let watched = pick_watched(&scopes);

        assert_eq!(watched.map(|s| s.label), Some("NEWER".to_string()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn no_watched_project_when_nobody_ran_local_agent_yet() {
        let root = std::env::temp_dir().join(format!("crater-unwatched-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("solo")).unwrap();
        fs::write(root.join("solo/opencode.jsonc"), r#"{"agent": {"qa": {}}}"#).unwrap();

        let scopes = project_scopes_in(&root);

        assert_eq!(pick_watched(&scopes), None);
        let _ = fs::remove_dir_all(&root);
    }
}
