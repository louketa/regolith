//! Building a theme, making it active, and installing what lives outside `~/.config/theme`.

use crate::ctx::{
    CLASSIC, Ctx, DEFAULT, read, trace, which, write, write_atomic, write_atomic_if_changed,
};
use crate::lua::Lua;
use crate::palette::{self, feature, label, load, palettes, variables};
use crate::reload::{notify_wezterm, reload_live, signal_shells};
use crate::state::{current, last_theme, set_state};
use anyhow::bail;
use regex::Regex;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use toml::{Table, Value};

/// Generates `build/<name>/` and returns the palette.
pub fn build(ctx: &Ctx, name: &str) -> anyhow::Result<Table> {
    let p = load(ctx, name)?;
    let out = ctx.build_dir(name);
    std::fs::create_dir_all(&out)?;
    crate::generate::all(ctx, &p, &out)?;
    Ok(p)
}

fn timestamp() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Writes WezTerm's theme file. With a WezTerm that confirms its reloads (`.theme_ack` exists) the file gets a
/// trailing nonce comment, so the reload can be recognised later (see [`wait_ack`]); returns that nonce.
fn write_wezterm(ctx: &Ctx, text: String) -> anyhow::Result<Option<String>> {
    let nonce = ctx
        .ack_file()
        .exists()
        .then(|| format!("{:x}", (timestamp() * 1e6) as u64));
    let body = match &nonce {
        Some(n) => format!("{text}-- nonce: {n}\n"),
        None => text,
    };
    write_atomic(ctx.wez_theme_file(), body)?;
    Ok(nonce)
}

/// Waits until WezTerm reports (in `.theme_ack`) that it reloaded the file tagged with `nonce`.
/// Returns how long that took, or `None` on timeout.
pub fn wait_ack(
    ctx: &Ctx,
    nonce: &str,
    timeout: std::time::Duration,
) -> Option<std::time::Duration> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if std::fs::read_to_string(ctx.ack_file()).is_ok_and(|c| c.trim_end().ends_with(nonce)) {
            return Some(start.elapsed());
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    None
}

/// Fast part of activating: `build/current` -> `build/<name>`, files that live elsewhere, and the
/// `.active` marker last, so shells only react once everything is in place.
/// Returns the nonce of WezTerm's theme file, when it was written and WezTerm confirms reloads.
pub fn install_core(ctx: &Ctx, name: &str, wezterm: bool) -> anyhow::Result<Option<String>> {
    // WezTerm first: it is the slowest to notice a changed file (~0.5 s), so it is also told directly (see
    // `notify_wezterm`) and everything else follows right behind, instead of lagging ~0.5 s the other way round.
    let mut nonce = None;
    if wezterm && ctx.winhome.exists() {
        nonce = write_wezterm(ctx, read(ctx.build_dir(name).join("wezterm.lua"))?)?;
        trace("install_core: arquivo do WezTerm gravado");
        if let Some(n) = &nonce {
            let sent = notify_wezterm(name, n);
            trace(&format!(
                "install_core: WezTerm avisado direto (enviado: {sent})"
            ));
        }
    }
    let cur = ctx.build.join("current");
    if cur.symlink_metadata().is_ok() {
        std::fs::remove_file(&cur)?;
    }
    std::os::unix::fs::symlink(name, &cur)?;
    trace("install_core: symlink current");
    let src = ctx.build_dir(name);
    write(
        ctx.home
            .join(".oh-my-zsh/custom/themes/theme-active.zsh-theme"),
        read(src.join("theme-active.zsh-theme"))?,
    )?;
    trace("install_core: tema do zsh");
    write(ctx.build.join(".active"), format!("{name} {}", timestamp()))?;
    trace("install_core: .active (shells/nvim reagem a partir daqui)");
    Ok(nonce)
}

fn sub_line(path: &Path, pattern: &str, replacement: &str) -> anyhow::Result<()> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let re = Regex::new(&format!("(?m){pattern}"))?;
    let new = re.replace_all(&text, regex::NoExpand(replacement));
    if new != text {
        std::fs::write(path, new.as_bytes())?;
    }
    Ok(())
}

pub(crate) fn detached(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid() only detaches the child into its own session before exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let _ = cmd.spawn();
}

/// wtf's own palette, put back by the classic theme.
const WTF_CLASSIC_COLORS: &str = "  # theme:begin clássico (cores originais do wtf)
  colors:
    border:
      focusable: darkslateblue
      focused: orange
      normal: gray
  # theme:end";

/// wtf has a single config file, so only the block between `# theme:begin` and `# theme:end` belongs
/// to the theme; the layout and modules around it are the user's. No markers (or no file): untouched.
fn install_wtf(cfg: &Path, colorize: bool, src: &Path) -> anyhow::Result<()> {
    let block = if colorize {
        read(src.join("wtf.colors.yml"))?
    } else {
        WTF_CLASSIC_COLORS.to_string()
    };
    sub_line(
        &cfg.join("wtf/config.yml"),
        r"(?s)[ ]*# theme:begin.*?# theme:end",
        block.trim_end(),
    )
}

/// spotatui's own palette (its "Default (Cyan)" preset), put back by the classic theme.
const SPOTATUI_CLASSIC_THEME: &str = "theme:
  preset: Default (Cyan)
  active: 0, 180, 180
  banner: 0, 200, 200
  error_border: 200, 0, 0
  error_text: 255, 100, 100
  hint: 200, 200, 0
  hovered: 180, 0, 180
  inactive: 128, 128, 128
  playbar_background: Reset
  playbar_progress: 0, 200, 200
  playbar_progress_text: 255, 255, 255
  playbar_text: Reset
  selected: 0, 200, 200
  text: Reset
  background: Reset
  header: Reset
  highlighted_lyrics: 0, 200, 200
";

/// spotatui rewrites its whole `config.yml` when it saves (comments are lost, so there can be no markers):
/// the top-level `theme:` block is what belongs to the theme, and only `preset: Custom` makes it count.
/// No such block (or no file): untouched.
fn install_spotatui(cfg: &Path, colorize: bool, src: &Path) -> anyhow::Result<()> {
    let block = if colorize {
        read(src.join("spotatui.theme.yml"))?
    } else {
        SPOTATUI_CLASSIC_THEME.to_string()
    };
    sub_line(
        &cfg.join("spotatui/config.yml"),
        r"^theme:[ \t]*\n(?:[ \t]+[^\n]*(?:\n|\z))*",
        &block,
    )
}

/// Slow part (btop, htop, pgcli, bat, git, Claude Code): runs after tmux/zsh/WezTerm already switched.
pub fn install_extras(ctx: &Ctx, name: &str) -> anyhow::Result<()> {
    let p = load(ctx, name)?;
    let src = ctx.build_dir(name);
    let colorize = palette::feature_on(&p, "colorize");
    let cfg = ctx.home.join(".config");

    // btop: generated theme (or back to the original for classic)
    let btop = cfg.join("btop/btop.conf");
    if colorize {
        write(
            cfg.join("btop/themes/theme.theme"),
            read(src.join("btop.theme"))?,
        )?;
        sub_line(&btop, r"^color_theme = .*$", r#"color_theme = "theme""#)?;
        sub_line(&btop, r"^truecolor = .*$", "truecolor = True")?;
    } else {
        sub_line(
            &btop,
            r"^color_theme = .*$",
            r#"color_theme = "/usr/share/btop/themes/adapta.theme""#,
        )?;
        sub_line(&btop, r"^truecolor = .*$", "truecolor = False")?;
    }

    // lazydocker: the whole config.yml belongs to the theme (colorize) or is empty (classic)
    write(
        cfg.join("lazydocker/config.yml"),
        if colorize {
            read(src.join("lazydocker.yml"))?
        } else {
            String::new()
        },
    )?;

    install_wtf(&cfg, colorize, &src)?;
    install_spotatui(&cfg, colorize, &src)?;

    // htop only takes its built-in schemes, which use the terminal's ANSI palette
    let htop = match feature(&p, "htop_scheme") {
        Some(v) => crate::template::py_str(v),
        None => "6".to_string(),
    };
    sub_line(
        &cfg.join("htop/htoprc"),
        r"^color_scheme=.*$",
        &format!("color_scheme={}", if colorize { htop } else { "0".into() }),
    )?;

    // pgcli: closest pygments style
    let pgcli = match feature(&p, "pgcli_style") {
        Some(v) => crate::template::py_str(v),
        None => "default".to_string(),
    };
    sub_line(
        &cfg.join("pgcli/config"),
        r"^syntax_style = .*$",
        &format!("syntax_style = {pgcli}"),
    )?;

    // bat: .tmTheme + cache (in the background: it only affects the next bat run and took ~400 ms)
    if colorize {
        write(
            cfg.join("bat/themes/theme.tmTheme"),
            read(src.join("bat.tmTheme"))?,
        )?;
        if let Some(bat) = which("bat") {
            detached(bat, &["cache", "--build"]);
        }
    }

    install_codex(ctx, colorize, &src)?;

    // git: include the delta file (a missing include file is ignored by git)
    let gitconfig = ctx.home.join(".gitconfig");
    let text = std::fs::read_to_string(&gitconfig).unwrap_or_default();
    if !text.contains("build/current/delta.gitconfig") {
        let include = "[include]\n\tpath = ~/.config/theme/build/current/delta.gitconfig\n";
        std::fs::write(
            &gitconfig,
            format!("{}\n{include}", text.trim_end_matches('\n')),
        )?;
    }

    install_vscode(ctx, colorize, &src)?;

    // Claude Code: applied afterwards, in the background and atomically (`theme _claude`).
    // Claude redraws the whole screen when it sees the theme change; if that overlapped the WezTerm
    // and tmux reloads the chat text would come out crooked.
    if ctx.home.join(".claude/settings.json").exists() {
        if let Ok(exe) = std::env::current_exe() {
            detached(exe, &["_claude", name, "0.9"]);
        }
    }
    Ok(())
}

/// Codex CLI: the same generated `.tmTheme` as bat, as `~/.codex/themes/regolith.tmTheme` + `theme = "regolith"` under
/// `[tui]` in config.toml (classic takes the line out again). The statusline comes from `~/.codex/scripts/statusline-codex.py`,
/// which already reads the Claude theme. No `~/.codex/config.toml` = Codex is not installed here: nothing to do.
fn install_codex(ctx: &Ctx, colorize: bool, src: &Path) -> anyhow::Result<()> {
    let dir = ctx.home.join(".codex");
    let config = dir.join("config.toml");
    if !config.exists() {
        return Ok(());
    }
    if colorize {
        write(
            dir.join("themes/regolith.tmTheme"),
            read(src.join("bat.tmTheme"))?,
        )?;
    }
    let text = read(&config)?;
    let theme_line = Regex::new(r#"(?m)^theme\s*=\s*"regolith"\s*\n?"#)?;
    let new = if colorize {
        if theme_line.is_match(&text) {
            return Ok(());
        }
        let header = Regex::new(r"(?m)^\[tui\]\s*$")?;
        if header.is_match(&text) {
            header
                .replacen(&text, 1, |c: &regex::Captures| {
                    format!("{}\ntheme = \"regolith\"", &c[0])
                })
                .into_owned()
        } else {
            format!(
                "{}\n\n[tui]\ntheme = \"regolith\"\n",
                text.trim_end_matches('\n')
            )
        }
    } else {
        theme_line.replace(&text, "").into_owned()
    };
    if new != text {
        write(&config, new)?;
    }
    Ok(())
}

/// Neutral base under the theme's colors: whatever the palette does not cover falls back to it. Light palettes
/// carry their own (`vscode.json` sets `workbench.colorTheme`), since a dark base leaks light-on-light tokens.
const VSCODE_BASE: &str = "Default Dark Modern";
const VSCODE_LIGHT_BASE: &str = "Default Light Modern";
const VSCODE_THEME_KEY: &str = "workbench.colorTheme";
const VSCODE_KEYS: [&str; 3] = [
    "workbench.colorCustomizations",
    "editor.tokenColorCustomizations",
    "editor.semanticTokenColorCustomizations",
];

type Json = serde_json::Value;
type JsonMap = serde_json::Map<String, Json>;

/// Merges the generated `vscode.json` (`Some`) into one settings file, or takes it out again (`None`, classic).
/// `saved` holds the user's own `workbench.colorTheme` (`Null` = they had none) so classic can give it back.
fn vscode_merge(cfg: &mut JsonMap, data: Option<&JsonMap>, saved: &mut Option<Json>) {
    match data {
        Some(data) => {
            let current = cfg.get(VSCODE_THEME_KEY).cloned();
            if saved.is_none()
                && !matches!(
                    current.as_ref().and_then(Json::as_str),
                    Some(VSCODE_BASE | VSCODE_LIGHT_BASE)
                )
            {
                *saved = Some(current.unwrap_or(Json::Null));
            }
            cfg.insert(VSCODE_THEME_KEY.into(), VSCODE_BASE.into());
            cfg.extend(data.clone());
        }
        None => {
            for k in VSCODE_KEYS {
                cfg.shift_remove(k);
            }
            match saved.take() {
                Some(Json::Null) => {
                    cfg.shift_remove(VSCODE_THEME_KEY);
                }
                Some(prev) => {
                    cfg.insert(VSCODE_THEME_KEY.into(), prev);
                }
                None => {}
            }
        }
    }
}

/// VS Code user dir: `AppData/Roaming/Code/User` under the Windows profile (WSL), or `~/.config/Code/User` on native Linux.
fn vscode_user_dir(ctx: &Ctx) -> PathBuf {
    let windows = ctx.winhome.join("AppData/Roaming/Code/User");
    if windows.is_dir() || ctx.winhome != ctx.home {
        windows
    } else {
        ctx.home.join(".config/Code/User")
    }
}

/// VS Code (Windows or native Linux): merges the theme into the user's settings.json and into each profile's (VS Code
/// re-reads them live). Only the theme's own keys are touched; a settings.json that is not plain JSON
/// (comments) is left alone. The user's original `workbench.colorTheme` is kept in `build/.vscode_orig.json`.
fn install_vscode(ctx: &Ctx, colorize: bool, src: &Path) -> anyhow::Result<()> {
    let base = vscode_user_dir(ctx);
    if !base.is_dir() {
        return Ok(());
    }
    let mut profiles: Vec<_> = std::fs::read_dir(base.join("profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("settings.json"))
        .collect();
    profiles.sort();
    let files = std::iter::once(base.join("settings.json")).chain(profiles);

    let orig_file = ctx.build.join(".vscode_orig.json");
    let mut orig: JsonMap = std::fs::read_to_string(&orig_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let data: Option<JsonMap> = if colorize {
        Some(serde_json::from_str(&read(src.join("vscode.json"))?)?)
    } else {
        None
    };

    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(Json::Object(mut cfg)) = serde_json::from_str::<Json>(&text) else {
            eprintln!(
                "theme: {} não é JSON puro (comentários?); VS Code não atualizado aí",
                path.display()
            );
            continue;
        };
        let key = path.strip_prefix(&base)?.to_string_lossy().into_owned();
        let mut saved = orig.remove(&key);
        vscode_merge(&mut cfg, data.as_ref(), &mut saved);
        if let Some(s) = saved {
            orig.insert(key, s);
        }
        let new = serde_json::to_string_pretty(&Json::Object(cfg))?;
        if new != text.trim_end_matches('\n') {
            atomic_write_new(&path, &new)?;
        }
    }
    write(
        orig_file,
        serde_json::to_string_pretty(&Json::Object(orig))?,
    )
}

/// Order chosen for latency: what the user sees first (WezTerm, tmux, shells) comes before the slow parts.
pub fn activate(ctx: &Ctx, name: &str) -> anyhow::Result<String> {
    trace("activate: início");
    let p = build(ctx, name)?;
    trace("activate: build");
    let nonce = install_core(ctx, name, true)?;
    // what is on screen switches first (tmux, shells), the bookkeeping (state files) after
    reload_live(ctx);
    trace("activate: tmux recarregado");
    signal_shells(ctx);
    trace("activate: shells sinalizados");
    // desktop (wallpaper crossfade, polybar, Plank): in the background, starts right away
    crate::desktop::spawn_now(ctx, name);
    set_state(ctx, name)?;
    if name != CLASSIC {
        write(ctx.last_file(), name)?;
    }
    trace("activate: estado gravado");
    install_extras(ctx, name)?;
    trace("activate: extras");
    // medição (THEME_TRACE): quanto o WezTerm leva para confirmar o reload do arquivo
    if let Some(n) =
        nonce.filter(|_| std::env::var_os("THEME_TRACE").is_some_and(|v| !v.is_empty()))
    {
        match wait_ack(ctx, &n, std::time::Duration::from_millis(2000)) {
            Some(d) => trace(&format!(
                "WezTerm confirmou o reload (+{:.0} ms depois de aguardar)",
                d.as_secs_f64() * 1000.0
            )),
            None => trace("WezTerm NÃO confirmou em 2 s"),
        }
    }
    sync_wezterm(ctx)?;
    trace("activate: sync_wezterm");
    Ok(format!("{name}: {}", label(&p)))
}

/// Light preview (used by the WezTerm picker): only what is seen — tmux bar and shell prompt/colors.
/// Does not change state, does not rewrite WezTerm's theme (the picker previews that itself) and skips the slow extras.
pub fn preview(ctx: &Ctx, name: &str) -> anyhow::Result<()> {
    preview_with(ctx, name, false)
}

/// Same as [`preview`] but also rewrites WezTerm's theme file, for callers that have no WezTerm-side
/// preview of their own (the hub's TEMAS tab). Text already on screen that uses the terminal's ANSI
/// palette (the weather forecast, `ls` colors…) then recolors along with the rest.
pub fn preview_wezterm(ctx: &Ctx, name: &str) -> anyhow::Result<()> {
    preview_with(ctx, name, true)
}

/// Preview for fast browsing (the tmux theme search): WezTerm is recolored only through [`notify_wezterm`] (a
/// temporary override, no nonce), WITHOUT rewriting its theme file. Writing the file makes WezTerm reload its whole
/// config (1 to 3 s), and that reload blocks it and delays every notification queued behind it. The caller ends with
/// `theme set` or `theme preview <original> --wezterm`, which write the file and drop the override.
pub fn preview_live(ctx: &Ctx, name: &str) -> anyhow::Result<()> {
    build(ctx, name)?;
    if ctx.winhome.exists() {
        notify_wezterm(name, "");
    }
    install_core(ctx, name, false)?;
    reload_live(ctx);
    signal_shells(ctx);
    // niri/Noctalia/wallpaper follow the preview too (no-op outside a niri/X11 desktop; the newest request wins)
    crate::desktop::spawn(ctx, name);
    Ok(())
}

fn preview_with(ctx: &Ctx, name: &str, wezterm: bool) -> anyhow::Result<()> {
    trace("preview: início");
    build(ctx, name)?;
    trace("preview: build");
    install_core(ctx, name, wezterm)?;
    reload_live(ctx);
    trace("preview: tmux recarregado");
    signal_shells(ctx);
    trace("preview: shells sinalizados");
    crate::desktop::spawn(ctx, name);
    Ok(())
}

/// Exports every theme (except classic) for WezTerm's picker: `<Windows home>/.wezterm_themes/`.
pub fn sync_wezterm(ctx: &Ctx) -> anyhow::Result<()> {
    if !ctx.winhome.exists() {
        return Ok(());
    }
    let names: Vec<String> = palettes(ctx).into_iter().filter(|n| n != CLASSIC).collect();
    let dir = ctx.wez_themes_dir();
    let mut entries = Vec::new();
    for n in &names {
        let p = load(ctx, n)?;
        let out = ctx.build_dir(n);
        std::fs::create_dir_all(&out)?;
        crate::generate::wezterm(&p, &variables(&p)?, &out)?;
        write_atomic_if_changed(dir.join(format!("{n}.lua")), read(out.join("wezterm.lua"))?)?;
        let c = palette::Keys::new(&p, "colors");
        entries.push(Lua::dict([
            ("name", Lua::str(n.clone())),
            ("label", Lua::Str(label(&p))),
            ("accent1", Lua::Str(c.at("accent1"))),
            ("accent2", Lua::Str(c.at("accent2"))),
            ("bg", Lua::Str(c.at("bg"))),
            ("fg", Lua::Str(c.at("fg"))),
        ]));
    }
    let last = std::fs::read_to_string(ctx.last_file())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| DEFAULT.to_string());
    let last = if names.contains(&last) {
        last
    } else {
        names.first().cloned().unwrap_or_default()
    };
    let index = Lua::dict([("names", Lua::List(entries)), ("last", Lua::Str(last))]);
    write_atomic_if_changed(
        dir.join("index.lua"),
        format!("-- gerado por `theme sync`\nreturn {}\n", index.render()),
    )?;
    // drop files of themes that no longer exist
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if path.extension().is_some_and(|e| e == "lua")
            && stem != "index"
            && !names.iter().any(|n| n == stem)
        {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

fn atomic_write_new(path: &Path, text: &str) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("theme")
    ));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Claude Code's theme (`~/.claude/themes/<name>.json` + `"theme"` in settings.json), delayed and atomic.
/// If the theme changed again during the wait, this request is dropped (the newest wins).
pub fn apply_claude(ctx: &Ctx, name: &str, delay: f64) -> anyhow::Result<()> {
    if delay > 0.0 {
        std::thread::sleep(std::time::Duration::from_secs_f64(delay));
    }
    if current(ctx) != name {
        return Ok(());
    }
    let settings = ctx.home.join(".claude/settings.json");
    if !settings.exists() {
        return Ok(());
    }
    let p = load(ctx, name)?;
    let claude = match feature(&p, "claude") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "dark-ansi".to_string(),
    };
    let want = if claude == "custom" {
        format!("custom:{name}")
    } else {
        claude.clone()
    };
    if claude == "custom" {
        atomic_write_new(
            &ctx.home.join(".claude/themes").join(format!("{name}.json")),
            &read(ctx.build_dir(name).join("claude-theme.json"))?,
        )?;
    }
    let bak = settings.with_file_name("settings.json.bak-theme");
    if !bak.exists() {
        std::fs::write(&bak, std::fs::read(&settings)?)?;
    }
    let text = read(&settings)?;
    let re = Regex::new(r#"(?m)^(\s*)"theme"\s*:\s*"[^"]*""#)?;
    let new = if re.is_match(&text) {
        re.replacen(&text, 1, |caps: &regex::Captures| {
            format!("{}\"theme\": \"{want}\"", &caps[1])
        })
        .into_owned()
    } else {
        // a settings.json without a "theme" key (Claude Code never wrote one): add it, or nothing would ever sync
        match text.find('{') {
            Some(i) => {
                let rest = &text[i + 1..];
                let comma = if rest.trim_start().starts_with('}') {
                    ""
                } else {
                    ","
                };
                format!("{}\n  \"theme\": \"{want}\"{comma}{rest}", &text[..=i])
            }
            None => text.clone(),
        }
    };
    if new != text {
        // SAME file (same inode): Claude Code watches settings.json, and a rename/atomic replace makes
        // the watcher lose the file and stop seeing theme changes. Overwrite, then truncate, so there is
        // never an instant with an empty file.
        use std::io::{Seek, SeekFrom, Write};
        let data = new.as_bytes();
        let mut fh = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&settings)?;
        fh.seek(SeekFrom::Start(0))?;
        fh.write_all(data)?;
        fh.set_len(data.len() as u64)?;
    }
    Ok(())
}

/// A standalone nvim colorscheme (no dependency on the theme system): `<dir>/colors/<name>.lua`.
pub fn export_nvim(ctx: &Ctx, name: &str, outdir: &Path) -> anyhow::Result<String> {
    build(ctx, name)?;
    let palette =
        read(ctx.build_dir(name).join("nvim.lua"))?.replace("-- gerado por `theme`\n", "");
    let palette = palette.trim();
    let src = read(ctx.home.join(".config/nvim/colors/theme.lua"))?;
    let inline = format!("local P = (function()\n{palette}\nend)()");
    let dofile = Regex::new(r"local P = dofile\([^\n]*\)")?;
    let mut out = dofile
        .replacen(&src, 1, regex::NoExpand(&inline))
        .into_owned();
    out = out.replace(
        "vim.g.colors_name = \"theme\"",
        &format!("vim.g.colors_name = \"{name}\""),
    );
    // `^-- Colorscheme genérico.*?\n(?=vim\.cmd)`: from the file start up to the first newline that precedes `vim.cmd`
    if out.starts_with("-- Colorscheme genérico") {
        if let Some(i) = out
            .match_indices('\n')
            .map(|(i, _)| i)
            .find(|i| out[i + 1..].starts_with("vim.cmd"))
        {
            out = format!(
                "-- {name}: colorscheme exportado do sistema `theme` (autocontido). Base wildcharm + fundo transparente.\n{}",
                &out[i + 1..]
            );
        }
    }
    let target = outdir.join("colors").join(format!("{name}.lua"));
    write(&target, out)?;
    Ok(format!("exportado: {}/colors/{name}.lua", outdir.display()))
}

pub fn ensure_exists(ctx: &Ctx, name: &str) -> anyhow::Result<()> {
    if !palettes(ctx).iter().any(|n| n == name) {
        bail!(
            "paleta '{name}' não existe. Disponíveis: {}",
            palettes(ctx).join(", ")
        );
    }
    Ok(())
}

pub fn next_theme(ctx: &Ctx, forward: bool) -> String {
    // classic (the original look) is outside the cycle: only via `toggle` / `set classic`
    let names: Vec<String> = palettes(ctx).into_iter().filter(|n| n != CLASSIC).collect();
    let cur = current(ctx);
    match names.iter().position(|n| *n == cur) {
        None => last_theme(ctx), // from classic the cycle restarts at the last used theme
        Some(i) => {
            let len = names.len();
            names[(if forward { i + 1 } else { i + len - 1 }) % len].clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(text: &str) -> JsonMap {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn vscode_theme_round_trips_through_classic() {
        let mut cfg = map(r#"{"a": 1, "workbench.colorTheme": "GitHub Dark Default", "z": 2}"#);
        let data = map(r##"{"workbench.colorCustomizations": {"editor.background": "#000000"}}"##);
        let mut saved = None;

        vscode_merge(&mut cfg, Some(&data), &mut saved);
        assert_eq!(cfg[VSCODE_THEME_KEY], VSCODE_BASE);
        assert!(cfg.contains_key("workbench.colorCustomizations"));
        assert_eq!(saved, Some(Json::from("GitHub Dark Default")));

        // switching to another theme keeps the first original, not our base
        vscode_merge(&mut cfg, Some(&data), &mut saved);
        assert_eq!(saved, Some(Json::from("GitHub Dark Default")));

        vscode_merge(&mut cfg, None, &mut saved);
        assert_eq!(
            cfg,
            map(r#"{"a": 1, "workbench.colorTheme": "GitHub Dark Default", "z": 2}"#)
        );
        assert_eq!(
            cfg.keys().collect::<Vec<_>>(),
            ["a", "workbench.colorTheme", "z"]
        );
        assert!(saved.is_none());
    }

    #[test]
    fn vscode_light_base_is_ours_to_replace_and_is_never_saved_as_the_users() {
        let mut cfg = map(r#"{"workbench.colorTheme": "Default Dark Modern"}"#);
        let light = map(
            r##"{"workbench.colorTheme": "Default Light Modern", "workbench.colorCustomizations": {}}"##,
        );
        let dark = map(r##"{"workbench.colorCustomizations": {}}"##);
        let mut saved = None;

        vscode_merge(&mut cfg, Some(&light), &mut saved);
        assert_eq!(cfg[VSCODE_THEME_KEY], VSCODE_LIGHT_BASE);
        vscode_merge(&mut cfg, Some(&dark), &mut saved);
        assert_eq!(cfg[VSCODE_THEME_KEY], VSCODE_BASE);
        assert!(saved.is_none());
    }

    #[test]
    fn vscode_without_a_theme_of_its_own_gets_none_back() {
        let mut cfg = map(r#"{"a": 1}"#);
        let data = map(r#"{"editor.tokenColorCustomizations": {}}"#);
        let mut saved = None;
        vscode_merge(&mut cfg, Some(&data), &mut saved);
        vscode_merge(&mut cfg, None, &mut saved);
        assert_eq!(cfg, map(r#"{"a": 1}"#));
    }

    fn wtf_dirs(tag: &str, config: Option<&str>) -> (std::path::PathBuf, std::path::PathBuf) {
        let base = std::env::temp_dir().join(format!("theme-wtf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("src")).unwrap();
        std::fs::create_dir_all(base.join("cfg/wtf")).unwrap();
        std::fs::write(
            base.join("src/wtf.colors.yml"),
            "  # theme:begin gerado\n  colors:\n    title: \"#112233\"\n  # theme:end\n",
        )
        .unwrap();
        if let Some(c) = config {
            std::fs::write(base.join("cfg/wtf/config.yml"), c).unwrap();
        }
        (base.join("cfg"), base.join("src"))
    }

    const WTF_CONFIG: &str = "wtf:\n  # theme:begin velho\n  colors:\n    title: \"#ffffff\"\n  # theme:end\n  mods:\n    uptime:\n      enabled: true\n";

    #[test]
    fn wtf_colors_are_replaced_between_the_markers_and_the_rest_is_kept() {
        let (cfg, src) = wtf_dirs("replace", Some(WTF_CONFIG));
        install_wtf(&cfg, true, &src).unwrap();
        let out = std::fs::read_to_string(cfg.join("wtf/config.yml")).unwrap();
        assert_eq!(
            out,
            "wtf:\n  # theme:begin gerado\n  colors:\n    title: \"#112233\"\n  # theme:end\n  mods:\n    uptime:\n      enabled: true\n"
        );
    }

    #[test]
    fn wtf_classic_goes_back_to_the_original_colors() {
        let (cfg, src) = wtf_dirs("classic", Some(WTF_CONFIG));
        install_wtf(&cfg, false, &src).unwrap();
        let out = std::fs::read_to_string(cfg.join("wtf/config.yml")).unwrap();
        assert!(
            out.contains("focusable: darkslateblue") && out.contains("focused: orange"),
            "{out}"
        );
        assert!(
            !out.contains("#ffffff") && out.contains("  mods:\n    uptime:"),
            "{out}"
        );
        assert_eq!(out.matches("# theme:begin").count(), 1);
    }

    fn spotatui_dirs(tag: &str, config: Option<&str>) -> (std::path::PathBuf, std::path::PathBuf) {
        let base =
            std::env::temp_dir().join(format!("theme-spotatui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("src")).unwrap();
        std::fs::create_dir_all(base.join("cfg/spotatui")).unwrap();
        std::fs::write(
            base.join("src/spotatui.theme.yml"),
            "theme:\n  preset: Custom\n  active: 1, 2, 3\n",
        )
        .unwrap();
        if let Some(c) = config {
            std::fs::write(base.join("cfg/spotatui/config.yml"), c).unwrap();
        }
        (base.join("cfg"), base.join("src"))
    }

    const SPOTATUI_CONFIG: &str = "behavior:\n  tick_rate_milliseconds: 250\ntheme:\n  preset: Nord\n  active: 9, 9, 9\n  text: Reset\nplugin_commands: null\nformat: null\n";

    #[test]
    fn spotatui_theme_block_is_replaced_and_the_rest_is_kept() {
        let (cfg, src) = spotatui_dirs("replace", Some(SPOTATUI_CONFIG));
        install_spotatui(&cfg, true, &src).unwrap();
        let out = std::fs::read_to_string(cfg.join("spotatui/config.yml")).unwrap();
        assert_eq!(
            out,
            "behavior:\n  tick_rate_milliseconds: 250\ntheme:\n  preset: Custom\n  active: 1, 2, 3\nplugin_commands: null\nformat: null\n"
        );
    }

    #[test]
    fn spotatui_theme_block_at_the_end_of_the_file_is_replaced() {
        let (cfg, src) = spotatui_dirs(
            "tail",
            Some("behavior:\n  a: 1\ntheme:\n  preset: Nord\n  text: Reset\n"),
        );
        install_spotatui(&cfg, true, &src).unwrap();
        let out = std::fs::read_to_string(cfg.join("spotatui/config.yml")).unwrap();
        assert_eq!(
            out,
            "behavior:\n  a: 1\ntheme:\n  preset: Custom\n  active: 1, 2, 3\n"
        );
    }

    #[test]
    fn spotatui_classic_goes_back_to_the_default_preset() {
        let (cfg, src) = spotatui_dirs("classic", Some(SPOTATUI_CONFIG));
        install_spotatui(&cfg, false, &src).unwrap();
        let out = std::fs::read_to_string(cfg.join("spotatui/config.yml")).unwrap();
        assert!(
            out.contains("preset: Default (Cyan)") && out.contains("active: 0, 180, 180"),
            "{out}"
        );
        assert!(
            !out.contains("Nord") && out.ends_with("plugin_commands: null\nformat: null\n"),
            "{out}"
        );
        assert_eq!(out.matches("theme:").count(), 1);
    }

    #[test]
    fn spotatui_config_without_theme_block_or_without_file_is_left_alone() {
        let plain = "behavior:\n  a: 1\n";
        let (cfg, src) = spotatui_dirs("plain", Some(plain));
        install_spotatui(&cfg, true, &src).unwrap();
        assert_eq!(
            std::fs::read_to_string(cfg.join("spotatui/config.yml")).unwrap(),
            plain
        );

        let (cfg, src) = spotatui_dirs("absent", None);
        install_spotatui(&cfg, true, &src).unwrap();
        assert!(!cfg.join("spotatui/config.yml").exists());
    }

    #[test]
    fn wtf_config_without_markers_or_without_file_is_left_alone() {
        let plain = "wtf:\n  colors:\n    title: red\n";
        let (cfg, src) = wtf_dirs("plain", Some(plain));
        install_wtf(&cfg, true, &src).unwrap();
        assert_eq!(
            std::fs::read_to_string(cfg.join("wtf/config.yml")).unwrap(),
            plain
        );

        let (cfg, src) = wtf_dirs("absent", None);
        install_wtf(&cfg, true, &src).unwrap();
        assert!(!cfg.join("wtf/config.yml").exists());
    }
}
