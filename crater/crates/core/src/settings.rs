//! Configurações do regolith que valem para os dois lados (TUI e GUI): `~/.config/regolith/settings.toml`.
//!
//! Só entra aqui o que faz sentido nas duas caras. O que é da janela (iniciar com o Windows, bandeja, sempre no topo)
//! mora no host da GUI (`crater/gui`), porque o TUI não tem janela.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

/// Telas que podem abrir primeiro: `(chave, rótulo)`. A chave é a mesma que o `hub` aceita na linha de comando
/// (`home` = a tela de Início); a GUI traduz cada uma para a sua rota.
pub const SCREENS: [(&str, &str); 9] = [
    ("home", "Início"),
    ("wtf", "WTF"),
    ("smith", "Mr Smith"),
    ("sistemas", "Sistemas"),
    ("gpu", "Modo GPU"),
    ("daily", "Daily"),
    ("ssh", "SSH"),
    ("avisos", "Avisos"),
    ("calc", "Calc"),
];

/// Abas que podem ser escondidas e reordenadas: `(chave, rótulo)`. Config fica sempre.
pub const TABS: [(&str, &str); 14] = [
    ("home", "Início"),
    ("wtf", "WTF"),
    ("megabrain", "Mega Brain"),
    ("smith", "Mr Smith"),
    ("sistemas", "Sistemas"),
    ("gpu", "GPU / Modos"),
    ("bots", "Bots"),
    ("daily", "Daily"),
    ("ssh", "SSH"),
    ("avisos", "Avisos"),
    ("calc", "Calc"),
    ("temas", "Temas"),
    ("prospeccao", "Prospecção"),
    ("criar", "Criar"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Transições e animações (zoom entre telas no TUI, movimento na GUI). Desligado = tudo instantâneo.
    pub animacoes: bool,
    /// Tela em que o regolith abre (chave de `SCREENS`).
    pub inicio: String,
    /// Sistemas fora das listas (TUI, painel lateral e GUI): `projeto` (inteiro) ou `projeto/sistema`. Nada é apagado nem parado.
    pub ocultos: Vec<String>,
    /// Painel mini (`hub mini`) à direita das janelas do tmux. Desligado, o `hub-mini auto` do `tmux.conf` não o liga.
    pub mini: bool,
    /// Nome na saudação do Início (vazio = saudação sem nome).
    pub nome: String,
    /// Recursos opcionais, desligados por padrão (ex.: `pstates`). Quem não liga não vê a tela nem a entrada.
    pub recursos: Vec<String>,
    /// Abas escondidas (chaves de `TABS`): somem do trilho da GUI e da faixa do TUI; os atalhos diretos continuam.
    pub abas_ocultas: Vec<String>,
    /// Ordem das abas (chaves de `TABS`); as que faltam vão para o fim, na ordem padrão.
    pub abas_ordem: Vec<String>,
    /// Mega Brain: o microfone desliga depois destes segundos em silêncio.
    pub megabrain_silencio: u32,
    /// Mega Brain: pedir confirmação antes de qualquer atalho (comandos sempre pedem).
    pub megabrain_confirmar: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            animacoes: true,
            inicio: "home".into(),
            ocultos: Vec::new(),
            mini: true,
            nome: String::new(),
            recursos: Vec::new(),
            abas_ocultas: Vec::new(),
            abas_ordem: Vec::new(),
            megabrain_silencio: 60,
            megabrain_confirmar: false,
        }
    }
}

pub fn path(home: &Path) -> PathBuf {
    paths::conf_file(home, "settings.toml")
}

impl Settings {
    /// Arquivo ausente ou ilegível = padrão: uma configuração quebrada nunca impede o regolith de abrir.
    pub fn load(file: &Path) -> Self {
        let mut s: Self = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        if !SCREENS.iter().any(|(k, _)| *k == s.inicio) {
            s.inicio = Self::default().inicio;
        }
        s
    }

    pub fn save(&self, file: &Path) -> anyhow::Result<()> {
        // um link (a pasta configuracoes) continua sendo link: grava no destino
        let file = &std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
        }
        let body = format!(
            "# regolith: configurações dos dois lados (TUI e GUI). A tela Configurações (GUI) e a CONFIG do TUI (`o` no Início, `O` nas telas) editam este arquivo.\n{}",
            toml::to_string(self).context("serializando")?
        );
        // grava num arquivo ao lado e renomeia: nunca deixa o settings.toml pela metade
        let tmp = file.with_extension("toml.tmp");
        std::fs::write(&tmp, body).with_context(|| format!("gravando {}", tmp.display()))?;
        std::fs::rename(&tmp, file).with_context(|| format!("gravando {}", file.display()))
    }

    /// Todas as chaves de `TABS`, na ordem escolhida.
    pub fn tab_order(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = Vec::new();
        let chosen = self.abas_ordem.iter().map(String::as_str);
        for key in chosen.chain(TABS.iter().map(|t| t.0)) {
            if let Some((k, _)) = TABS.iter().find(|t| t.0 == key)
                && !out.contains(k)
            {
                out.push(k);
            }
        }
        out
    }

    pub fn tab_hidden(&self, key: &str) -> bool {
        self.abas_ocultas.iter().any(|k| k == key)
    }

    pub fn toggle_tab(&mut self, key: &str) {
        if self.tab_hidden(key) {
            self.abas_ocultas.retain(|k| k != key);
        } else {
            self.abas_ocultas.push(key.into());
        }
    }

    /// Move a aba `delta` posições (negativo = para cima).
    pub fn move_tab(&mut self, key: &str, delta: isize) {
        let mut order = self.tab_order();
        let Some(i) = order.iter().position(|k| *k == key) else {
            return;
        };
        let to = i.saturating_add_signed(delta).min(order.len() - 1);
        let item = order.remove(i);
        order.insert(to, item);
        self.abas_ordem = order.into_iter().map(String::from).collect();
    }

    /// O recurso opcional `name` está ligado.
    pub fn has(&self, name: &str) -> bool {
        self.recursos.iter().any(|r| r == name)
    }

    /// O sistema está oculto, por ele mesmo ou pelo projeto.
    pub fn hides(&self, project: &str, id: &str) -> bool {
        self.ocultos
            .iter()
            .any(|o| o == project || o.split_once('/') == Some((project, id)))
    }

    pub fn set_hidden(&mut self, target: &str, hidden: bool) {
        self.ocultos.retain(|o| o != target);
        if hidden {
            self.ocultos.push(target.to_string());
            self.ocultos.sort();
        }
    }

    /// Aplica uma alteração vinda da tela (a GUI manda JSON, o TUI chama direto). Valida antes de mexer.
    pub fn set(&mut self, key: &str, value: &serde_json::Value) -> anyhow::Result<()> {
        match key {
            "animacoes" => {
                self.animacoes = value
                    .as_bool()
                    .context("animacoes pede verdadeiro ou falso")?
            }
            "mini" => self.mini = value.as_bool().context("mini pede verdadeiro ou falso")?,
            "megabrain_confirmar" => {
                self.megabrain_confirmar = value
                    .as_bool()
                    .context("megabrain_confirmar pede verdadeiro ou falso")?
            }
            "megabrain_silencio" => {
                let n = value.as_u64().filter(|n| (10..=3600).contains(n));
                self.megabrain_silencio =
                    n.context("megabrain_silencio: de 10 a 3600 segundos")? as u32;
            }
            "inicio" => {
                let v = value.as_str().context("inicio pede um texto")?;
                if !SCREENS.iter().any(|(k, _)| *k == v) {
                    bail!("tela desconhecida: {v}");
                }
                self.inicio = v.to_string();
            }
            "ocultar" => {
                let target = value["alvo"].as_str().filter(|t| !t.is_empty());
                let target = target.context("ocultar pede o alvo")?;
                let hidden = value["oculto"].as_bool();
                self.set_hidden(target, hidden.context("ocultar pede verdadeiro ou falso")?);
            }
            "aba" => {
                let key = value["alvo"].as_str().context("aba pede o alvo")?;
                let hidden = value["oculto"]
                    .as_bool()
                    .context("aba pede verdadeiro ou falso")?;
                if hidden != self.tab_hidden(key) {
                    self.toggle_tab(key);
                }
            }
            "mover_aba" => {
                let key = value["alvo"].as_str().context("mover_aba pede o alvo")?;
                let delta = value["delta"].as_i64().context("mover_aba pede o passo")?;
                self.move_tab(key, delta as isize);
            }
            other => bail!("configuração desconhecida: {other}"),
        }
        Ok(())
    }

    /// Próxima tela da lista (o TUI percorre com as setas); `step` negativo volta.
    pub fn cycle_inicio(&mut self, step: i32) {
        let n = SCREENS.len() as i32;
        let cur = SCREENS
            .iter()
            .position(|(k, _)| *k == self.inicio)
            .unwrap_or(0) as i32;
        self.inicio = SCREENS[((cur + step).rem_euclid(n)) as usize].0.to_string();
    }
}

/// Liga ou desliga agora o painel mini no tmux que estiver aberto (`~/.local/bin/hub-mini on|off`). A escolha que
/// sobrevive ao tmux reiniciar é o `mini` do `settings.toml`, que o `hub-mini auto` lê. Devolve o texto para a tela.
pub fn apply_mini(home: &Path, on: bool) -> anyhow::Result<String> {
    use std::process::{Command, Stdio};
    let script = home.join(".local/bin/hub-mini");
    if !script.exists() {
        return Ok("salvo; o hub-mini não está instalado (rode hub-sync)".into());
    }
    let tmux_up = Command::new("tmux")
        .arg("info")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !tmux_up {
        return Ok("salvo; vale quando o tmux abrir".into());
    }
    let out = Command::new(&script)
        .arg(if on { "on" } else { "off" })
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("rodando {}", script.display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", err.trim().trim_start_matches("hub-mini: "));
    }
    Ok(if on {
        "painel mini ligado"
    } else {
        "painel mini desligado"
    }
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("regolith-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("settings.toml")
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(Settings::load(&tmp("missing")), Settings::default());
    }

    #[test]
    fn broken_file_gives_defaults() {
        let f = tmp("broken");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "animacoes = [[[").unwrap();
        assert_eq!(Settings::load(&f), Settings::default());
    }

    #[test]
    fn roundtrip_and_partial_file() {
        let f = tmp("roundtrip");
        let mut s = Settings::default();
        s.set("animacoes", &json!(false)).unwrap();
        s.set("inicio", &json!("wtf")).unwrap();
        s.set("mini", &json!(false)).unwrap();
        s.save(&f).unwrap();
        // o hub-mini procura esta linha exata para não ligar o painel
        assert!(
            std::fs::read_to_string(&f)
                .unwrap()
                .lines()
                .any(|l| l == "mini = false")
        );
        assert_eq!(Settings::load(&f), s);
        // arquivo com só uma chave: o resto fica no padrão
        std::fs::write(&f, "animacoes = false\n").unwrap();
        let p = Settings::load(&f);
        assert!(!p.animacoes);
        assert_eq!(p.inicio, "home");
        assert!(p.mini, "arquivo antigo, sem a chave: painel ligado");
    }

    #[test]
    fn unknown_screen_in_file_falls_back() {
        let f = tmp("screen");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "inicio = \"nada\"\n").unwrap();
        assert_eq!(Settings::load(&f).inicio, "home");
    }

    #[test]
    fn set_validates() {
        let mut s = Settings::default();
        assert!(s.set("animacoes", &json!("sim")).is_err());
        assert!(s.set("inicio", &json!("nada")).is_err());
        assert!(s.set("mini", &json!(0)).is_err());
        assert!(s.set("x", &json!(1)).is_err());
        assert_eq!(s, Settings::default(), "alteração inválida não muda nada");
    }

    #[test]
    fn hiding_a_project_or_one_system_survives_the_file() {
        let f = tmp("ocultos");
        let mut s = Settings::default();
        s.set("ocultar", &json!({"alvo": "loja", "oculto": true}))
            .unwrap();
        s.set("ocultar", &json!({"alvo": "app/worker", "oculto": true}))
            .unwrap();
        s.save(&f).unwrap();
        let mut s = Settings::load(&f);
        assert!(s.hides("loja", "back") && s.hides("app", "worker"));
        assert!(!s.hides("app", "back") && !s.hides("loja-prod", "back"));
        s.set_hidden("loja", false);
        assert!(!s.hides("loja", "back"));
        assert!(s.set("ocultar", &json!({"alvo": ""})).is_err());
    }

    #[test]
    fn tabs_can_be_hidden_and_reordered() {
        let mut s = Settings::default();
        assert_eq!(s.tab_order().len(), TABS.len());
        s.move_tab("ssh", -100);
        assert_eq!(s.tab_order()[0], "ssh");
        assert_eq!(s.tab_order()[1], "home");
        s.toggle_tab("calc");
        assert!(s.tab_hidden("calc"));
        s.toggle_tab("calc");
        assert!(!s.tab_hidden("calc"));
    }

    #[test]
    fn optional_features_are_off_unless_listed() {
        let f = tmp("recursos");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        assert!(!Settings::default().has("pstates"));
        std::fs::write(&f, "nome = \"Ana\"\nrecursos = [\"pstates\"]\n").unwrap();
        let s = Settings::load(&f);
        assert!(s.has("pstates") && !s.has("bots"));
        assert_eq!(s.nome, "Ana");
    }

    #[test]
    fn cycle_wraps_both_ways() {
        let mut s = Settings::default();
        s.cycle_inicio(-1);
        assert_eq!(s.inicio, "calc");
        s.cycle_inicio(1);
        assert_eq!(s.inicio, "home");
    }
}
