//! Telling running programs that the theme changed: tmux and the registered zsh shells.

use crate::ctx::Ctx;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn tmux_cmd() -> Command {
    let mut cmd = Command::new("tmux");
    if let Some(sock) = std::env::var_os("THEME_TMUX_SOCKET").filter(|s| !s.is_empty()) {
        cmd.arg("-L").arg(sock);
    }
    cmd.env_remove("TMUX")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn tmux_ok(args: &[&str]) -> bool {
    tmux_cmd().args(args).status().is_ok_and(|s| s.success())
}

fn tmux_conf(ctx: &Ctx) -> String {
    ctx.build.join("current/tmux.conf").display().to_string()
}

/// Reloads what is running: tmux (default server). WezTerm and nvim watch files.
pub fn reload_live(ctx: &Ctx) {
    if std::env::var_os("THEME_NO_RELOAD").is_some_and(|v| !v.is_empty()) {
        return;
    }
    if tmux_ok(&["has-session"]) {
        // only the generated color file (idempotent): never re-read the whole tmux.conf, which would
        // re-run tpm/plugins, binds and cumulative options on every switch/preview
        tmux_ok(&["source-file", &tmux_conf(ctx)]);
        tmux_ok(&["refresh-client", "-S"]);
    }
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Asks WezTerm to switch to `name` right now (OSC 1337 `SetUserVar=theme_switch=<name>:<nonce>`), instead of waiting
/// ~0.5 s for it to notice the changed theme file and reload. `nonce` is the tag of that file: WezTerm drops its
/// temporary override once the file with the same nonce loads.
/// Under tmux the sequence goes through the active pane of every client (`allow-passthrough` wraps it); outside tmux,
/// through the controlling terminal, if there is one. Returns whether it was sent anywhere.
pub fn notify_wezterm(name: &str, nonce: &str) -> bool {
    let osc = format!(
        "\x1b]1337;SetUserVar=theme_switch={}\x07",
        base64(format!("{name}:{nonce}").as_bytes())
    );
    let mut ttys: Vec<String> = Vec::new();
    if let Ok(out) = tmux_cmd()
        .stdout(Stdio::piped())
        .args(["list-clients", "-F", "#{pane_tty}"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let t = line.trim();
            if !t.is_empty() && !ttys.iter().any(|x| x == t) {
                ttys.push(t.to_string());
            }
        }
    }
    let mut sent = false;
    let wrap = |inner: &str| format!("\x1bPtmux;{}\x1b\\", inner.replace('\x1b', "\x1b\x1b"));
    let open = |path: &str| {
        std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(path)
    };
    use std::os::unix::fs::OpenOptionsExt;
    for t in &ttys {
        if let Ok(mut f) = open(t) {
            sent |= f.write_all(wrap(&osc).as_bytes()).is_ok();
        }
    }
    if ttys.is_empty() {
        if let Ok(mut f) = open("/dev/tty") {
            sent |= f.write_all(osc.as_bytes()).is_ok();
        }
    }
    sent
}

/// Tells the zsh shells that registered themselves in `build/shells/<pid>` to reload colors and prompt.
pub fn signal_shells(ctx: &Ctx) {
    let Ok(entries) = std::fs::read_dir(ctx.build.join("shells")) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let alive_zsh = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<i32>().ok())
            .filter(|pid| {
                std::fs::read_to_string(Path::new("/proc").join(pid.to_string()).join("comm"))
                    .is_ok_and(|c| c.trim() == "zsh")
            });
        match alive_zsh {
            // SAFETY: a plain SIGUSR1 to a pid we just verified is a zsh that registered for it.
            Some(pid) if unsafe { libc::kill(pid, libc::SIGUSR1) } == 0 => {}
            _ => {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Clears tmux state that accumulated over time and forces a full redraw.
pub fn repair(ctx: &Ctx) -> String {
    if !tmux_ok(&["has-session"]) {
        return "tmux não está rodando; nada a reparar".into();
    }
    let out = tmux_cmd()
        .stdout(Stdio::piped())
        .args(["show", "-g", "terminal-overrides"])
        .output();
    let before = out
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0);
    tmux_ok(&["set", "-g", "terminal-overrides", "linux*:AX@,*:Tc"]);
    tmux_ok(&["source-file", &tmux_conf(ctx)]);
    tmux_ok(&["refresh-client"]);
    format!(
        "tmux: terminal-overrides {before} -> 2 entradas; tema recarregado; clientes redesenhados"
    )
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_matches_the_standard_alphabet_and_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(
            base64(b"light-rose-pine-dawn:65ec"),
            "bGlnaHQtcm9zZS1waW5lLWRhd246NjVlYw=="
        );
    }
}
