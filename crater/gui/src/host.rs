//! O que é da janela, não do regolith: iniciar com o sistema, ficar em segundo plano (bandeja), sempre no topo,
//! instância única. Fica num `host.json` ao lado do `console.log`, no lado da máquina que roda a janela (no Windows,
//! `%LOCALAPPDATA%\regolith-gui`), porque o TUI não tem janela e o host precisa ler isso antes de a página existir.
//! As configurações que valem para os dois lados ficam no `regolith-core` (`settings.toml`).

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

/// Só o Windows tem bandeja nesta casca (o Arch/niri usa a barra do noctalia; sem ícone de bandeja, "segundo plano"
/// prenderia a janela escondida).
pub const TRAY: bool = cfg!(windows);

/// Argumento da linha de comando: abre direto na bandeja (usado pelo "iniciar com o sistema").
pub const HIDDEN_ARG: &str = "--oculto";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cfg {
    /// Abre junto com o login.
    pub autostart: bool,
    /// Fechar a janela só a esconde (o regolith continua na bandeja).
    pub background: bool,
    /// A janela fica acima das outras.
    pub on_top: bool,
    /// No login abre direto na bandeja, sem mostrar a janela.
    pub start_hidden: bool,
    /// Janela escondida ou minimizada: as telas param de atualizar (poupa CPU e o WSL).
    pub pause_hidden: bool,
}

impl Default for Cfg {
    fn default() -> Self {
        Self {
            autostart: false,
            background: false,
            on_top: false,
            start_hidden: false,
            pause_hidden: true,
        }
    }
}

impl Cfg {
    pub fn load(dir: &Path) -> Self {
        let v: Value = std::fs::read_to_string(dir.join("host.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let d = Self::default();
        let b = |k: &str, def: bool| v.get(k).and_then(Value::as_bool).unwrap_or(def);
        let mut c = Self {
            autostart: b("autostart", d.autostart),
            background: b("background", d.background),
            on_top: b("on_top", d.on_top),
            start_hidden: b("start_hidden", d.start_hidden),
            pause_hidden: b("pause_hidden", d.pause_hidden),
        };
        c.normalize();
        c
    }

    pub fn save(&self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let tmp = dir.join("host.json.tmp");
        if std::fs::write(&tmp, self.state_json().to_string()).is_ok() {
            let _ = std::fs::rename(tmp, dir.join("host.json"));
        }
    }

    /// Regras entre as opções: sem bandeja não há segundo plano, e abrir escondido precisa do segundo plano.
    fn normalize(&mut self) {
        self.background &= TRAY;
        self.start_hidden &= self.background;
    }

    /// Aplica uma alteração da página; `false` = chave desconhecida.
    pub fn set(&mut self, key: &str, on: bool) -> bool {
        match key {
            "autostart" => self.autostart = on,
            "background" => self.background = on,
            "on_top" => self.on_top = on,
            "start_hidden" => self.start_hidden = on,
            "pause_hidden" => self.pause_hidden = on,
            _ => return false,
        }
        self.normalize();
        true
    }

    /// O que a página recebe (`window.__host`).
    pub fn state_json(&self) -> Value {
        json!({
            "autostart": self.autostart,
            "background": self.background,
            "on_top": self.on_top,
            "start_hidden": self.start_hidden,
            "pause_hidden": self.pause_hidden,
            "caps": { "tray": TRAY },
            "os": if cfg!(windows) { "windows" } else { "linux" },
        })
    }

    /// A janela começa escondida (login com "abrir na bandeja").
    pub fn hides_on_start(&self) -> bool {
        self.background && self.start_hidden
    }
}

/// Registra (ou remove) a abertura junto com o login. Windows: chave `Run` do usuário; Linux: `~/.config/autostart`.
pub fn sync_autostart(cfg: &Cfg, exe: &Path) -> Result<(), String> {
    let hidden = cfg.hides_on_start();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let mut cmd = std::process::Command::new("reg.exe");
        if cfg.autostart {
            let value = if hidden {
                format!("\"{}\" {HIDDEN_ARG}", exe.display())
            } else {
                format!("\"{}\"", exe.display())
            };
            cmd.args([
                "add", KEY, "/v", "Regolith", "/t", "REG_SZ", "/d", &value, "/f",
            ]);
        } else {
            cmd.args(["delete", KEY, "/v", "Regolith", "/f"]);
        }
        cmd.creation_flags(0x0800_0000);
        let out = cmd.output().map_err(|e| format!("reg.exe: {e}"))?;
        // apagar uma entrada que já não existe não é erro
        if !out.status.success() && cfg.autostart {
            return Err("não consegui gravar no registro do Windows".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .ok_or("HOME não definido")?;
        let file = home.join(".config/autostart/regolith.desktop");
        if !cfg.autostart {
            let _ = std::fs::remove_file(&file);
            return Ok(());
        }
        std::fs::create_dir_all(file.parent().unwrap_or(&home)).map_err(|e| e.to_string())?;
        let arg = if hidden {
            format!(" {HIDDEN_ARG}")
        } else {
            String::new()
        };
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=Regolith\nExec={}{arg}\nIcon=regolith\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&file, body).map_err(|e| e.to_string())
    }
}

/// Resultado de tentar ser a única janela aberta.
pub enum Claim {
    /// Somos a primeira: o listener fica escutando pedidos de "mostrar" de uma segunda execução.
    Primary(TcpListener),
    /// Já havia uma janela; ela foi avisada e esta execução deve sair.
    Handed,
    /// Não deu para saber (porta ocupada por outro programa): abre normalmente, sem instância única.
    Unknown,
}

const PORT: u16 = 47619;

fn addr() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, PORT))
}

pub fn claim() -> Claim {
    match TcpListener::bind(addr()) {
        Ok(l) => Claim::Primary(l),
        Err(_) => {
            // alguém já tem a porta: se for o regolith ele responde "ok" e mostra a janela
            if let Ok(mut s) = TcpStream::connect_timeout(&addr(), Duration::from_millis(400)) {
                let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
                if writeln!(s, "show").is_ok() {
                    let mut line = String::new();
                    if BufReader::new(&s).read_line(&mut line).is_ok() && line.trim() == "ok" {
                        return Claim::Handed;
                    }
                }
            }
            Claim::Unknown
        }
    }
}

/// Escuta os pedidos de "mostrar" (segunda execução) e chama `on_show` para cada um.
pub fn serve(listener: TcpListener, on_show: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_ok() && line.trim() == "show" {
                let _ = writeln!(stream, "ok");
                on_show();
            }
        }
    });
}

/// O que um clique na bandeja pede à janela.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Action {
    Show,
    Quit,
}

#[cfg(windows)]
pub struct Tray(#[allow(dead_code)] tray_icon::TrayIcon);

#[cfg(windows)]
impl Tray {
    /// Ícone da bandeja: clique esquerdo mostra a janela; o menu tem "Abrir" e "Sair". Precisa ser criado na thread do
    /// laço de eventos (é ela que bombeia as mensagens do Windows).
    pub fn new(icon_rgba: &[u8], on: impl Fn(Action) + Send + Sync + 'static) -> Option<Self> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let on = std::sync::Arc::new(on);
        let menu = Menu::new();
        let open = MenuItem::with_id("abrir", "Abrir o regolith", true, None);
        let quit = MenuItem::with_id("sair", "Sair", true, None);
        menu.append_items(&[&open, &quit]).ok()?;
        let icon = Icon::from_rgba(icon_rgba.to_vec(), 64, 64).ok()?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("regolith")
            .with_icon(icon)
            .build()
            .ok()?;
        let a = on.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                a(Action::Show);
            }
        }));
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| match e.id.0.as_str() {
            "abrir" => on(Action::Show),
            "sair" => on(Action::Quit),
            _ => {}
        }));
        Some(Self(tray))
    }
}

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn new(_icon: &[u8], _on: impl Fn(Action) + Send + Sync + 'static) -> Option<Self> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_hidden_needs_background_and_background_needs_a_tray() {
        let mut c = Cfg::default();
        assert!(c.set("start_hidden", true));
        assert!(!c.start_hidden, "sem segundo plano não abre escondida");
        c.set("background", true);
        assert_eq!(c.background, TRAY);
        if TRAY {
            c.set("start_hidden", true);
            assert!(c.hides_on_start());
            c.set("background", false);
            assert!(
                !c.start_hidden,
                "desligar o segundo plano desliga abrir escondida"
            );
        }
        assert!(!c.set("x", true));
    }

    #[test]
    fn roundtrip_through_host_json() {
        let d = std::env::temp_dir().join(format!("regolith-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(Cfg::load(&d), Cfg::default());
        let mut c = Cfg::default();
        c.set("on_top", true);
        c.set("pause_hidden", false);
        c.save(&d);
        assert_eq!(Cfg::load(&d), c);
        let _ = std::fs::remove_dir_all(&d);
    }
}
