//! Mega Brain: o microfone que age como atalho do computador. Ouve pelo motor na placa (`ouvido`, só onde ele foi
//! instalado), casa a frase com um atalho de `megabrain.toml` e executa. O TUI e a GUI só desenham o `Snapshot`.

use crate::home_src::percent_encode;
use anyhow::Context;
use serde::Serialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

pub const FILE: &str = "megabrain.toml";
pub const DEFAULT: &str = include_str!("megabrain.toml");
/// Marca do nosso processo do ouvido; as sessões do Claude usam `ouvido-<sessão>`.
const MARK: &str = "megabrain";
const BUSY: i32 = 75;
const KEEP_LOG: usize = 30;
/// Roda o ouvido preso à nossa entrada: se quem ligou morrer (até por `kill -9`), a entrada fecha e o grupo inteiro cai,
/// em vez de o microfone ficar ligado sozinho.
const WATCH: &str = r#"exec 3<&0
(cat <&3 >/dev/null; kill -TERM 0) &
"$@" </dev/null 3<&- &
wait $!"#;
const SYSTEM32: &str = "/mnt/c/Windows/System32";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Nota,
    Link,
    Programa,
    Comando,
}

pub const ACTIONS: [&str; 4] = ["nota", "link", "programa", "comando"];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shortcut {
    pub id: String,
    pub nome: String,
    pub falar: Vec<String>,
    pub tipo: Action,
    pub alvo: String,
    pub confirmar: bool,
}

pub fn path(home: &Path) -> PathBuf {
    paths::conf_file(home, FILE)
}

/// O arquivo do usuário ou, sem ele, os atalhos que vêm com o regolith.
pub fn text(home: &Path) -> String {
    std::fs::read_to_string(path(home)).unwrap_or_else(|_| DEFAULT.to_string())
}

pub fn parse(text: &str) -> Result<Vec<Shortcut>, String> {
    let table: toml::Table = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let mut out = Vec::new();
    for (id, value) in table {
        let t = value
            .as_table()
            .ok_or_else(|| format!("{id}: esperava um bloco"))?;
        let str_of = |k: &str| {
            t.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let falar: Vec<String> = t
            .get("falar")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter(|s| !words(s).is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let tipo = match str_of("tipo").as_str() {
            "nota" => Action::Nota,
            "link" => Action::Link,
            "programa" => Action::Programa,
            "comando" => Action::Comando,
            other => return Err(format!("{id}: tipo desconhecido \"{other}\"")),
        };
        let alvo = str_of("alvo");
        if tipo != Action::Nota && alvo.is_empty() {
            return Err(format!("{id}: falta o alvo"));
        }
        if tipo == Action::Link
            && !["https://", "http://", "mailto:"]
                .iter()
                .any(|p| alvo.starts_with(p))
        {
            return Err(format!("{id}: o link precisa começar com https://"));
        }
        let nome = str_of("nome");
        out.push(Shortcut {
            nome: if nome.is_empty() { id.clone() } else { nome },
            // comando roda no shell: voz mal entendida não pode disparar sozinha
            confirmar: tipo == Action::Comando
                || t.get("confirmar")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            id,
            falar,
            tipo,
            alvo,
        });
    }
    Ok(out)
}

/// Palavra sem acento, caixa e pontuação ("E-mail." e "email" são a mesma).
fn plain(word: &str) -> String {
    word.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' => 'e',
            'í' | 'ì' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' => 'o',
            'ú' | 'ü' | 'ù' => 'u',
            'ç' => 'c',
            other => other,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// `(palavra como foi dita, palavra para comparar)`.
fn words(text: &str) -> Vec<(&str, String)> {
    text.split_whitespace()
        .map(|w| (w, plain(w)))
        .filter(|(_, p)| !p.is_empty())
        .collect()
}

fn starts(said: &[(&str, String)], phrase: &str) -> Option<usize> {
    let want = words(phrase);
    (!want.is_empty() && said.len() >= want.len() && want.iter().zip(said).all(|(w, s)| w.1 == s.1))
        .then_some(want.len())
}

fn tail(said: &[(&str, String)]) -> String {
    let text: Vec<&str> = said.iter().map(|w| w.0).collect();
    text.join(" ")
        .trim_matches(|c: char| c.is_whitespace() || ",.;:".contains(c))
        .to_string()
}

/// O atalho dito e o resto da frase. Vale a frase mais longa; "mega brain" na frente é ignorado.
pub fn matching(list: &[Shortcut], heard: &str) -> Option<(usize, String)> {
    let mut said = words(heard);
    for filler in ["mega brain", "megabrain"] {
        if let Some(n) = starts(&said, filler) {
            said.drain(..n);
        }
    }
    let (index, used) = list
        .iter()
        .enumerate()
        .flat_map(|(i, s)| s.falar.iter().map(move |p| (i, p)))
        .filter_map(|(i, p)| Some((i, starts(&said, p)?)))
        // empate: fica o que aparece primeiro no arquivo
        .max_by_key(|&(i, n)| (n, usize::MAX - i))?;
    Some((index, tail(&said[used..])))
}

/// Se a frase termina em `word`, devolve o que veio antes.
fn ending(heard: &str, word: &str) -> Option<String> {
    let said = words(heard);
    let n = words(word).len();
    (n > 0 && said.len() >= n && starts(&said[said.len() - n..], word).is_some())
        .then(|| tail(&said[..said.len() - n]))
}

fn is_wsl() -> bool {
    std::env::var_os("HUB_FORCE_NATIVE").is_none_or(|v| v.is_empty())
        && std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .is_ok_and(|v| v.to_lowercase().contains("microsoft"))
}

/// Sobe e esquece (uma thread espera o filho para não sobrar zumbi).
fn detach(mut cmd: Command) -> std::io::Result<()> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    thread::spawn(move || child.wait());
    Ok(())
}

fn open_link(url: &str) -> anyhow::Result<()> {
    let mut cmd = if is_wsl() {
        // o protocolo de URL aceita `&` e `%` sem passar pelo cmd
        let mut c = Command::new(format!("{SYSTEM32}/rundll32.exe"));
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    cmd.arg(url);
    detach(cmd).context("não consegui abrir o navegador")
}

/// Executa um atalho que não é nota. `texto` nunca vira parte de um comando: vai codificado no link ou por variável.
fn execute(s: &Shortcut, texto: &str) -> anyhow::Result<()> {
    match s.tipo {
        Action::Nota => Ok(()),
        Action::Link => open_link(&s.alvo.replace("{texto}", &percent_encode(texto))),
        Action::Programa if is_wsl() => {
            let mut c = Command::new(format!("{SYSTEM32}/cmd.exe"));
            c.args(["/c", "start", "", &s.alvo]).current_dir("/mnt/c");
            detach(c).with_context(|| format!("não consegui abrir {}", s.alvo))
        }
        Action::Programa => {
            let names: &[&str] = if s.alvo == "chrome" {
                &["google-chrome-stable", "google-chrome", "chromium"]
            } else {
                &[]
            };
            names
                .iter()
                .copied()
                .chain([s.alvo.as_str()])
                .find(|n| detach(Command::new(n)).is_ok())
                .map(drop)
                .with_context(|| format!("não achei o programa {}", s.alvo))
        }
        Action::Comando => {
            let mut c = Command::new("bash");
            c.args(["-c", &s.alvo]).env("TEXTO", texto);
            detach(c).context("não consegui rodar o comando")
        }
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A mesma pasta das notas de voz do Claude: a escolhida em Criar > Voz ou "Notas de voz" nos Documentos.
fn notes_dir(home: &Path) -> anyhow::Result<PathBuf> {
    let chosen = crate::voz_conf::get(home, "voz")
        .ok()
        .and_then(|v| v.get("pasta_notas")?.as_str().map(String::from))
        .filter(|p| !p.is_empty());
    if let Some(p) = chosen {
        return Ok(match p.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(p),
        });
    }
    if !is_wsl() {
        return Ok(home.join("Documentos/Notas de voz"));
    }
    let shell = format!("{SYSTEM32}/WindowsPowerShell/v1.0/powershell.exe");
    let docs = output(
        &shell,
        &[
            "-NoProfile",
            "-Command",
            "[Environment]::GetFolderPath('MyDocuments')",
        ],
    )
    .and_then(|d| output("wslpath", &["-u", &d]))
    .context("não achei a pasta Documentos do Windows")?;
    Ok(PathBuf::from(docs).join("Notas de voz"))
}

fn show_note(file: &Path) {
    let opened = if is_wsl() {
        output("wslpath", &["-w", &file.to_string_lossy()]).is_some_and(|win| {
            let mut c = Command::new(format!("{SYSTEM32}/notepad.exe"));
            c.arg(win);
            detach(c).is_ok()
        })
    } else {
        false
    };
    if !opened && !is_wsl() {
        let mut c = Command::new("xdg-open");
        c.arg(file);
        let _ = detach(c);
    }
}

// ---------- o ouvido ----------

enum Heard {
    Phrase(String),
    Info(String),
}

struct Ear {
    child: Child,
    rx: Receiver<Heard>,
}

fn pump(pipe: impl Read + Send + 'static, tx: Sender<Heard>, make: fn(String) -> Heard) {
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            if tx.send(make(line)).is_err() {
                break;
            }
        }
    });
}

fn runtime_dir() -> String {
    std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())
}

fn script(home: &Path) -> PathBuf {
    home.join(".claude/skills/ditado/ouvido/ouvido.sh")
}

/// Por que não dá para ouvir nesta máquina (`None` = dá).
pub fn unavailable(home: &Path) -> Option<&'static str> {
    if !paths::config_dir(home).join("ouvido.on").exists() {
        Some("o ouvido na placa não está ligado nesta máquina: as opções funcionam no clique")
    } else if !script(home).is_file() {
        Some("falta o mod ditado em ~/.claude/skills (rode scripts/restore.sh)")
    } else {
        None
    }
}

impl Ear {
    fn start(home: &Path, silence: u32) -> anyhow::Result<Self> {
        let lock = format!("{}/claude-ouvido.lock", runtime_dir());
        // o `Child` guarda a ponta de escrita da entrada: ela só fecha quando o ouvido é descartado ou o processo morre
        let mut child = Command::new("bash")
            .args(["-c", WATCH, "ouvido"])
            .args(["flock", "--no-fork", "--nonblock"])
            .args(["--conflict-exit-code", "75", &lock])
            .arg(script(home))
            .args(["--marca", MARK, "--silencio", &silence.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .context("não consegui ligar o ouvido")?;
        let (tx, rx) = channel();
        pump(
            child.stdout.take().context("sem saída")?,
            tx.clone(),
            Heard::Phrase,
        );
        pump(child.stderr.take().context("sem erros")?, tx, Heard::Info);
        Ok(Self { child, rx })
    }

    /// Encerra o grupo todo (o `parec` junto) sem travar quem chamou.
    fn stop(mut self) {
        // SAFETY: sinaliza só o grupo de processos criado para este ouvido.
        unsafe { libc::killpg(self.child.id() as libc::pid_t, libc::SIGTERM) };
        thread::spawn(move || self.child.wait());
    }
}

// ---------- a sessão ----------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Off,
    Loading,
    Listening,
    Hearing,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub ok: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub path: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pending {
    pub id: String,
    pub nome: String,
    pub texto: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub status: Status,
    /// Aviso de que não há ouvido nesta máquina.
    pub unavailable: Option<String>,
    /// Outro ouvinte (uma sessão do Claude) está com o microfone.
    pub busy: bool,
    pub heard: String,
    pub note: Option<Note>,
    pub pending: Option<Pending>,
    pub shortcuts: Vec<Shortcut>,
    /// O mais novo primeiro.
    pub log: Vec<Entry>,
    pub error: Option<String>,
    pub finish_word: String,
}

type Runner = fn(&Shortcut, &str) -> anyhow::Result<()>;

pub struct Brain {
    home: PathBuf,
    shortcuts: Vec<Shortcut>,
    ear: Option<Ear>,
    status: Status,
    busy: bool,
    heard: String,
    note: Option<Note>,
    pending: Option<Pending>,
    log: Vec<Entry>,
    error: Option<String>,
    finish_word: String,
    /// Configurações > Mega Brain.
    pub silence: u32,
    pub confirm_all: bool,
    last_info: String,
    runner: Runner,
}

impl Brain {
    pub fn new(home: PathBuf) -> Self {
        let mut brain = Self {
            home,
            shortcuts: Vec::new(),
            ear: None,
            status: Status::Off,
            busy: false,
            heard: String::new(),
            note: None,
            pending: None,
            log: Vec::new(),
            error: None,
            finish_word: "finish".into(),
            silence: 60,
            confirm_all: false,
            last_info: String::new(),
            runner: execute,
        };
        brain.reload();
        brain
    }

    /// Relê os atalhos e as configurações (podem ter mudado em Criar ou Config).
    pub fn reload(&mut self) {
        match parse(&text(&self.home)) {
            Ok(list) => {
                self.shortcuts = list;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{FILE}: {e}")),
        }
        let settings = crate::settings::Settings::load(&crate::settings::path(&self.home));
        self.silence = settings.megabrain_silencio.max(10);
        self.confirm_all = settings.megabrain_confirmar;
        if let Some(w) = crate::voz_conf::get(&self.home, "voz")
            .ok()
            .and_then(|v| v.get("enviar")?.as_str().map(String::from))
        {
            self.finish_word = w;
        }
    }

    /// Muda uma configuração do Mega Brain (a mesma do `settings.toml`) e relê.
    pub fn set_option(&mut self, key: &str, value: &serde_json::Value) {
        let file = crate::settings::path(&self.home);
        let mut settings = crate::settings::Settings::load(&file);
        match settings.set(key, value).and_then(|()| settings.save(&file)) {
            Ok(()) => self.reload(),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    pub fn active(&self) -> bool {
        self.ear.is_some()
    }

    fn say(&mut self, ok: bool, text: impl Into<String>) {
        self.log.insert(
            0,
            Entry {
                ok,
                text: text.into(),
            },
        );
        self.log.truncate(KEEP_LOG);
    }

    pub fn listen(&mut self) {
        if self.ear.is_some() || unavailable(&self.home).is_some() {
            return;
        }
        self.reload();
        self.busy = false;
        match Ear::start(&self.home, self.silence) {
            Ok(ear) => {
                self.ear = Some(ear);
                self.status = Status::Loading;
                self.last_info.clear();
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    /// Desliga o ouvido das sessões do Claude e ouve aqui.
    pub fn take_mic(&mut self) {
        let _ = Command::new("pkill")
            .args(["-f", "ouvido.py --marca ouvido-"])
            .status();
        let lock = format!("{}/claude-ouvido.lock", runtime_dir());
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until && output("flock", &["--nonblock", &lock, "true"]).is_none() {
            thread::sleep(Duration::from_millis(100));
        }
        self.listen();
    }

    /// Desliga o microfone; uma nota aberta é fechada e mostrada.
    pub fn stop(&mut self) {
        if let Some(ear) = self.ear.take() {
            ear.stop();
        }
        self.status = Status::Off;
        self.pending = None;
        self.finish_note();
    }

    pub fn finish_note(&mut self) {
        let Some(note) = self.note.take() else { return };
        if note.lines.is_empty() {
            let _ = std::fs::remove_file(&note.path);
            return self.say(false, "nota vazia: nada foi salvo");
        }
        show_note(Path::new(&note.path));
        self.say(true, format!("nota salva em {}", note.path));
    }

    fn write_note(&mut self, line: &str) {
        let Some(note) = &mut self.note else { return };
        if line.is_empty() {
            return;
        }
        let written = std::fs::OpenOptions::new()
            .append(true)
            .open(&note.path)
            .and_then(|mut f| writeln!(f, "{line}"));
        match written {
            Ok(()) => note.lines.push(line.to_string()),
            Err(e) => self.error = Some(format!("nota: {e}")),
        }
    }

    fn start_note(&mut self, first: &str) {
        if self.note.is_none() {
            let made = notes_dir(&self.home).and_then(|dir| {
                std::fs::create_dir_all(&dir)?;
                let stamp = output("date", &["+%Y-%m-%d-%H%M%S"]).unwrap_or_default();
                let file = dir.join(format!("nota-{stamp}.txt"));
                std::fs::File::create(&file)?;
                Ok(file)
            });
            match made {
                Ok(file) => {
                    self.note = Some(Note {
                        path: file.to_string_lossy().into_owned(),
                        lines: Vec::new(),
                    });
                    self.say(true, "anotando");
                }
                Err(e) => return self.say(false, format!("nota: {e:#}")),
            }
        }
        self.write_note(first);
        // sem ouvido ligado não há o que anotar: liga
        self.listen();
    }

    /// Aciona um atalho pelo `id` (clique ou tecla). Os que pedem confirmação ficam pendentes.
    pub fn run(&mut self, id: &str, texto: &str) {
        let Some(s) = self.shortcuts.iter().find(|s| s.id == id).cloned() else {
            return self.say(false, "atalho não existe mais");
        };
        if s.tipo != Action::Nota && (s.confirmar || self.confirm_all) {
            self.pending = Some(Pending {
                id: s.id,
                nome: s.nome,
                texto: texto.into(),
            });
            return;
        }
        self.act(&s, texto);
    }

    fn act(&mut self, s: &Shortcut, texto: &str) {
        if s.tipo == Action::Nota {
            return self.start_note(texto);
        }
        let label = if texto.is_empty() {
            s.nome.clone()
        } else {
            format!("{}: {texto}", s.nome)
        };
        match (self.runner)(s, texto) {
            Ok(()) => self.say(true, label),
            Err(e) => self.say(false, format!("{label} ({e:#})")),
        }
    }

    pub fn confirm(&mut self, yes: bool) {
        let Some(p) = self.pending.take() else { return };
        if !yes {
            return self.say(false, format!("{}: cancelado", p.nome));
        }
        if let Some(s) = self.shortcuts.iter().find(|s| s.id == p.id).cloned() {
            self.act(&s, &p.texto);
        }
    }

    /// Uma frase transcrita.
    pub fn hear(&mut self, phrase: &str) {
        let phrase = phrase.trim();
        if words(phrase).is_empty() {
            return;
        }
        self.heard = phrase.to_string();
        if self.note.is_some() {
            let finish = self.finish_word.clone();
            match ending(phrase, &finish).or_else(|| ending(phrase, "terminar nota")) {
                Some(before) => {
                    self.write_note(&before);
                    self.finish_note();
                }
                None => self.write_note(phrase),
            }
            return;
        }
        if self.pending.is_some() {
            let said = words(phrase);
            let any = |list: &[&str]| list.iter().any(|w| starts(&said, w).is_some());
            if any(&["confirma", "confirmar", "confirm", "sim"]) {
                return self.confirm(true);
            }
            if any(&["cancela", "cancelar", "cancel", "não"]) {
                return self.confirm(false);
            }
        }
        match matching(&self.shortcuts, phrase) {
            Some((i, texto)) => {
                let id = self.shortcuts[i].id.clone();
                self.run(&id, &texto);
            }
            None => self.say(false, format!("não entendi: {phrase}")),
        }
    }

    /// Consome o que o ouvido mandou. `true` = algo mudou.
    pub fn tick(&mut self) -> bool {
        let Some(ear) = &mut self.ear else {
            return false;
        };
        // olha a saída antes do estado do processo, para não perder a última frase
        let exited = ear.child.try_wait().ok().flatten();
        let messages: Vec<Heard> = ear.rx.try_iter().collect();
        let mut changed = !messages.is_empty();
        for m in messages {
            match m {
                Heard::Phrase(p) => {
                    self.status = Status::Listening;
                    self.hear(&p);
                }
                Heard::Info(line) => {
                    if line.starts_with("pode falar") || line.contains("de fala") {
                        self.status = Status::Listening;
                    } else if line.starts_with("[ouvindo]") {
                        self.status = Status::Hearing;
                    } else if !line.trim().is_empty() {
                        self.last_info = line;
                    }
                }
            }
        }
        if let Some(status) = exited
            && self.ear.is_some()
        {
            self.ear = None;
            self.status = Status::Off;
            match status.code() {
                Some(0) => self.say(false, "microfone desligado por silêncio"),
                Some(BUSY) => self.busy = true,
                _ => self.error = Some(format!("o ouvido parou: {}", self.last_info)),
            }
            self.finish_note();
            changed = true;
        }
        changed
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            status: self.status,
            unavailable: unavailable(&self.home).map(String::from),
            busy: self.busy,
            heard: self.heard.clone(),
            note: self.note.clone(),
            pending: self.pending.clone(),
            shortcuts: self.shortcuts.clone(),
            log: self.log.clone(),
            error: self.error.clone(),
            finish_word: self.finish_word.clone(),
        }
    }
}

impl Drop for Brain {
    fn drop(&mut self) {
        if let Some(ear) = self.ear.take() {
            ear.stop();
        }
    }
}

#[cfg(test)]
mod tests;
