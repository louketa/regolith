//! regolith-gui: janela do regolith (wry: WebView2 no Windows, WebKitGTK no Arch nativo; HTML+CSS).
//!
//! Esta casca só faz três coisas: abre a janela sem moldura, serve a interface embutida em `ui/`
//! (protocolo `app://`) e liga a página ao `regolith-api`, repassando as linhas de JSON nos dois sentidos.
//! No Windows o `regolith-api` roda no WSL (via `wsl.exe`); no Arch nativo roda como processo filho direto. Regra de negócio nenhuma mora aqui: tudo vem dos crates do TUI via `regolith-api`.
//!
//! Desenvolvimento: `REGOLITH_UI_DIR=<pasta ui>` serve os arquivos do disco (sem recompilar).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod host;

use std::borrow::Cow;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{ResizeDirection, WindowBuilder};
use wry::http::{Request, Response};
use wry::{WebContext, WebViewBuilder};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "linux")]
use tao::platform::unix::WindowExtUnix;
#[cfg(windows)]
use tao::platform::windows::WindowBuilderExtWindows;
#[cfg(target_os = "linux")]
use wry::WebViewBuilderExtUnix;

/// Interface embutida (caminho publicado, tipo MIME, conteúdo).
const ASSETS: &[(&str, &str, &str)] = &[
    (
        "index.html",
        "text/html; charset=utf-8",
        include_str!("../ui/index.html"),
    ),
    (
        "css/app.css",
        "text/css; charset=utf-8",
        include_str!("../ui/css/app.css"),
    ),
    (
        "js/contrast.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/contrast.js"),
    ),
    (
        "js/core.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/core.js"),
    ),
    (
        "js/icons.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/icons.js"),
    ),
    (
        "js/home.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/home.js"),
    ),
    (
        "js/systems.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/systems.js"),
    ),
    (
        "js/gpu.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/gpu.js"),
    ),
    (
        "js/pstates.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/pstates.js"),
    ),
    (
        "js/qwen.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/qwen.js"),
    ),
    (
        "js/renders.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/renders.js"),
    ),
    (
        "js/gpuhub.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/gpuhub.js"),
    ),
    (
        "js/brain.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/brain.js"),
    ),
    (
        "js/wtf.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/wtf.js"),
    ),
    (
        "js/smith.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/smith.js"),
    ),
    (
        "js/calc.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/calc.js"),
    ),
    (
        "js/prospect.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/prospect.js"),
    ),
    (
        "js/ssh.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/ssh.js"),
    ),
    (
        "js/avisos.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/avisos.js"),
    ),
    (
        "js/daily.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/daily.js"),
    ),
    (
        "js/bots.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/bots.js"),
    ),
    (
        "js/settings.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/settings.js"),
    ),
    (
        "js/themes.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/themes.js"),
    ),
    (
        "js/palette.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/palette.js"),
    ),
    (
        "js/app.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/app.js"),
    ),
    (
        "js/custom.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/custom.js"),
    ),
    (
        "js/studio.js",
        "text/javascript; charset=utf-8",
        include_str!("../ui/js/studio.js"),
    ),
];

/// Ícone 64x64 em RGBA cru (gerado de `assets/regolith.svg`).
const ICON_RGBA: &[u8] = include_bytes!("../assets/icon-64.rgba");

/// Endereço da interface: o WebView2 serve esquemas próprios como `http://app.localhost`; o WebKitGTK como `app://localhost`.
#[cfg(windows)]
const HOME_URL: &str = "http://app.localhost/index.html";
#[cfg(not(windows))]
const HOME_URL: &str = "app://localhost/index.html";

/// Manda erros do JavaScript para o `console.log` do app (diagnóstico sem abrir as ferramentas de desenvolvedor).
const CONSOLE_HOOK: &str = r#"
(() => {
  const send = (t) => { try { window.ipc.postMessage('@log:' + t); } catch (e) {} };
  window.addEventListener('error', (e) => send('erro: ' + e.message + ' @ ' + (e.filename || '').split('/').pop() + ':' + e.lineno));
  window.addEventListener('unhandledrejection', (e) => send('promessa: ' + (e.reason && e.reason.message || e.reason)));
  const ce = console.error;
  console.error = (...a) => { send('console.error: ' + a.join(' ')); ce.apply(console, a); };
})();
"#;

/// Cor de fundo antes da página pintar (evita o clarão branco): o `--bg-deep` do tema padrão.
const BOOT_BG: (u8, u8, u8, u8) = (13, 15, 22, 255);

enum Ev {
    /// Linha de JSON vinda do `regolith-api`.
    Line(String),
    /// O `regolith-api` fechou (ou nem subiu); o número é a geração que caiu (queda de uma geração antiga é ignorada).
    Down(u64, String),
    /// Comando da página para a janela (`@min`, `@max`...).
    Cmd(String),
    /// Mostrar a janela (clique na bandeja ou segunda execução do programa).
    Show,
    /// Sair de vez (menu da bandeja).
    Quit,
}

struct Backend {
    gen_: AtomicU64,
    child: Mutex<Option<Child>>,
    stdin: Mutex<Option<ChildStdin>>,
}

impl Backend {
    fn start(self: &Arc<Self>, proxy: &EventLoopProxy<Ev>) {
        self.stop();
        let gen_ = self.gen_.fetch_add(1, Ordering::SeqCst) + 1;
        let mut cmd = api_command();
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ =
                    proxy.send_event(Ev::Down(gen_, format!("não consegui abrir o wsl.exe: {e}")));
                return;
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *lock(&self.stdin) = child.stdin.take();
        *lock(&self.child) = Some(child);

        let tx = proxy.clone();
        thread::spawn(move || {
            let mut err = String::new();
            if let Some(e) = stderr {
                // erros do sh/wsl (ex.: binário não instalado) ajudam a explicar a queda
                for l in BufReader::new(e).lines().map_while(Result::ok).take(4) {
                    err.push_str(l.trim_matches('\0'));
                    err.push(' ');
                }
            }
            let _ = tx.send_event(Ev::Down(gen_, err));
        });
        let tx = proxy.clone();
        thread::spawn(move || {
            if let Some(out) = stdout {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if tx.send_event(Ev::Line(line)).is_err() {
                        return;
                    }
                }
            }
        });
    }

    fn send(&self, line: &str) {
        if let Some(stdin) = lock(&self.stdin).as_mut() {
            let _ = writeln!(stdin, "{line}");
            let _ = stdin.flush();
        }
    }

    fn stop(&self) {
        *lock(&self.stdin) = None; // EOF: a API derruba o que subiu e sai sozinha
        if let Some(mut c) = lock(&self.child).take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Windows: o `regolith-api` mora no WSL. Arch nativo: é um binário comum em `~/.local/bin`.
#[cfg(windows)]
fn api_command() -> Command {
    let mut cmd = Command::new("wsl.exe");
    if let Ok(distro) = std::env::var("REGOLITH_DISTRO") {
        cmd.args(["-d", &distro]);
    }
    cmd.args(["-e", "sh", "-c", "exec \"$HOME/.local/bin/regolith-api\""]);
    cmd
}

#[cfg(not(windows))]
fn api_command() -> Command {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let local = home.join(".local/bin/regolith-api");
    Command::new(if local.exists() {
        local
    } else {
        PathBuf::from("regolith-api")
    })
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn asset(ui_dir: Option<&Path>, path: &str) -> Option<(String, Vec<u8>)> {
    let path = if path.is_empty() { "index.html" } else { path };
    let (_, mime, embedded) = ASSETS.iter().find(|(p, _, _)| *p == path)?;
    // pasta de desenvolvimento primeiro; se não der para ler (WSL desligado, pasta movida), usa a cópia embutida
    if let Some(bytes) = ui_dir.and_then(|dir| std::fs::read(dir.join(path)).ok()) {
        return Some((mime.to_string(), bytes));
    }
    Some((mime.to_string(), embedded.as_bytes().to_vec()))
}

fn open_url(url: &str) {
    // só http(s): a página nunca manda outra coisa, mas o host não confia nisso
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", url]);
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = cmd.spawn();
}

fn resize_direction(name: &str) -> Option<ResizeDirection> {
    Some(match name {
        "N" => ResizeDirection::North,
        "S" => ResizeDirection::South,
        "E" => ResizeDirection::East,
        "W" => ResizeDirection::West,
        "NE" => ResizeDirection::NorthEast,
        "NW" => ResizeDirection::NorthWest,
        "SE" => ResizeDirection::SouthEast,
        "SW" => ResizeDirection::SouthWest,
        _ => return None,
    })
}

/// Fechar: com o segundo plano ligado (e a bandeja de pé) só esconde a janela; senão encerra tudo.
fn close_or_hide(
    window: &tao::window::Window,
    webview: &wry::WebView,
    backend: &Backend,
    has_tray: bool,
    flow: &mut ControlFlow,
    tell: &dyn Fn(&wry::WebView, bool),
) {
    if has_tray {
        window.set_visible(false);
        tell(webview, false);
    } else {
        backend.stop();
        *flow = ControlFlow::Exit;
    }
}

fn main() -> wry::Result<()> {
    // `regolith-gui.exe gpu` abre direto numa tela (home, systems, gpu, themes); `--oculto` abre na bandeja
    let args: Vec<String> = std::env::args().skip(1).collect();
    let view: String = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .filter(|v| {
            v.chars()
                .all(|c| c.is_ascii_lowercase() || matches!(c, '/' | '?' | '='))
        })
        .unwrap_or_default();
    let data_dir = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|d| d.join("regolith-gui"))
        .unwrap_or_else(|| std::env::temp_dir().join("regolith-gui"));
    // A interface é lida do disco: `REGOLITH_UI_DIR` manda; senão `ui-dir.txt` (gravado pelo gui-build.sh, aponta para
    // `crater/gui/ui` do repositório). Assim mudar JS/CSS/HTML vale na próxima abertura, sem recompilar nem fechar a janela.
    let dev_ui = std::env::var_os("REGOLITH_UI_DIR").map(PathBuf::from);
    let ui_dir: Option<PathBuf> = dev_ui.clone().or_else(|| {
        let txt = std::fs::read_to_string(data_dir.join("ui-dir.txt")).ok()?;
        let dir = PathBuf::from(txt.trim());
        dir.join("index.html").is_file().then_some(dir)
    });
    // uma janela só: abrir de novo (atalho, Zebar) traz a que já existe de volta, mesmo escondida na bandeja
    let listener = match host::claim() {
        host::Claim::Handed => return Ok(()),
        host::Claim::Primary(l) => Some(l),
        host::Claim::Unknown => None,
    };
    let mut cfg = host::Cfg::load(&data_dir);
    let start_hidden = args.iter().any(|a| a == host::HIDDEN_ARG) && cfg.hides_on_start();
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    if let Some(l) = listener {
        let p = proxy.clone();
        host::serve(l, move || {
            let _ = p.send_event(Ev::Show);
        });
    }
    let exe = std::env::current_exe().unwrap_or_default();

    let builder = WindowBuilder::new()
        .with_title("regolith")
        .with_inner_size(LogicalSize::new(1360.0, 840.0))
        .with_min_inner_size(LogicalSize::new(960.0, 600.0))
        .with_decorations(false)
        .with_background_color(BOOT_BG)
        .with_always_on_top(cfg.on_top)
        .with_visible(!start_hidden)
        .with_window_icon(tao::window::Icon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok());
    #[cfg(windows)]
    let builder = builder.with_undecorated_shadow(true);
    let window = builder.build(&event_loop).expect("janela");

    let log_path = data_dir.join("console.log");
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = std::fs::write(&log_path, "");
    let mut context = WebContext::new(Some(data_dir.clone()));

    let backend = Arc::new(Backend {
        gen_: AtomicU64::new(0),
        child: Mutex::new(None),
        stdin: Mutex::new(None),
    });

    let ipc_proxy = proxy.clone();
    let ipc_backend = Arc::clone(&backend);
    let dir = ui_dir.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color(BOOT_BG)
        .with_initialization_script(CONSOLE_HOOK)
        .with_devtools(cfg!(debug_assertions) || dev_ui.is_some())
        .with_custom_protocol("app".into(), move |_, req: Request<Vec<u8>>| {
            let path = req.uri().path().trim_start_matches('/');
            match asset(dir.as_deref(), path) {
                Some((mime, bytes)) => Response::builder()
                    .header("Content-Type", mime)
                    .header("Cache-Control", "no-store")
                    .body(Cow::Owned(bytes))
                    .unwrap_or_default(),
                None => Response::builder()
                    .status(404)
                    .body(Cow::Borrowed(&b"nao encontrado"[..]))
                    .unwrap_or_default(),
            }
        })
        .with_ipc_handler(move |req: Request<String>| {
            let msg = req.into_body();
            if msg.starts_with('@') {
                let _ = ipc_proxy.send_event(Ev::Cmd(msg));
            } else {
                ipc_backend.send(&msg);
            }
        })
        .with_url(format!("{HOME_URL}#{view}"));
    #[cfg(not(target_os = "linux"))]
    let webview = webview.build(&window)?;
    #[cfg(target_os = "linux")]
    let webview = webview.build_gtk(window.default_vbox().expect("gtk vbox"))?;

    backend.start(&proxy);

    let tray_proxy = proxy.clone();
    let make_tray = move || {
        host::Tray::new(ICON_RGBA, {
            let p = tray_proxy.clone();
            move |a| {
                let _ = p.send_event(match a {
                    host::Action::Show => Ev::Show,
                    host::Action::Quit => Ev::Quit,
                });
            }
        })
    };
    let mut tray = if cfg.background { make_tray() } else { None };
    // tela escondida ou minimizada: a página para de atualizar quando a opção está ligada
    let tell_visible = |wv: &wry::WebView, on: bool| {
        let _ = wv.evaluate_script(&format!("window.__vis&&window.__vis({on})"));
    };

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Ev::Show) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
                tell_visible(&webview, true);
            }
            Event::UserEvent(Ev::Quit) => {
                backend.stop();
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Ev::Line(line)) => {
                let _ = webview.evaluate_script(&format!("window.__rx({line})"));
            }
            Event::UserEvent(Ev::Down(g, _)) if g != backend.gen_.load(Ordering::SeqCst) => {}
            Event::UserEvent(Ev::Down(_, why)) => {
                let why = why.replace('\\', "\\\\").replace('\'', "\\'");
                let _ = webview.evaluate_script(&format!("window.__down('{}')", why.trim()));
            }
            Event::UserEvent(Ev::Cmd(cmd)) => match cmd.as_str() {
                "@drag" => {
                    let _ = window.drag_window();
                }
                "@min" => window.set_minimized(true),
                "@max" => {
                    window.set_maximized(!window.is_maximized());
                }
                "@close" => close_or_hide(
                    &window,
                    &webview,
                    &backend,
                    tray.is_some(),
                    flow,
                    &tell_visible,
                ),
                "@host" => {
                    let _ =
                        webview.evaluate_script(&format!("window.__host({})", cfg.state_json()));
                }
                "@restart" => backend.start(&proxy),
                other => {
                    if let Some(dir) = other.strip_prefix("@resize:").and_then(resize_direction) {
                        let _ = window.drag_resize_window(dir);
                    } else if let Some(line) = other.strip_prefix("@log:") {
                        use std::io::Write as _;
                        if let Ok(mut f) = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&log_path)
                        {
                            let _ = writeln!(f, "{line}");
                        }
                    } else if let Some(z) =
                        other.strip_prefix("@zoom:").and_then(|s| s.parse::<f64>().ok())
                    {
                        // Ctrl + / Ctrl - da página: zoom nativo do webview (o layout recalcula certo)
                        let _ = webview.zoom(z.clamp(0.5, 2.0));
                    } else if let Some(url) = other.strip_prefix("@open:") {
                        open_url(url);
                    } else if let Some((key, val)) =
                        other.strip_prefix("@set:").and_then(|s| s.split_once('='))
                    {
                        // opção da janela: aplica na hora, guarda no host.json e devolve o estado novo (e o erro, se houver)
                        let mut error = String::new();
                        if cfg.set(key, val == "1") {
                            window.set_always_on_top(cfg.on_top);
                            if cfg.background && tray.is_none() {
                                tray = make_tray();
                            } else if !cfg.background {
                                tray = None;
                            }
                            if matches!(key, "autostart" | "background" | "start_hidden") {
                                if let Err(e) = host::sync_autostart(&cfg, &exe) {
                                    error = e;
                                }
                            }
                            cfg.save(&data_dir);
                        }
                        let err = error.replace('\\', "\\\\").replace('\'', "\\'");
                        let _ = webview.evaluate_script(&format!(
                            "window.__host({},'{err}')",
                            cfg.state_json()
                        ));
                    }
                }
            },
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let _ = webview.evaluate_script(&format!(
                    "window.__maxState&&window.__maxState({})",
                    window.is_maximized()
                ));
                tell_visible(&webview, !window.is_minimized());
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => close_or_hide(
                &window,
                &webview,
                &backend,
                tray.is_some(),
                flow,
                &tell_visible,
            ),
            _ => {}
        }
    });
}
