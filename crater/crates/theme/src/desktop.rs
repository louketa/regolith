//! The desktop (native Linux/X11 only): wallpaper crossfade, polybar colors, the Plank dock theme, the
//! Openbox window theme and the rofi colors.
//!
//! `theme set` only spawns `theme _desktop <name>` in the background (see [`spawn`]), so switching stays
//! fast and the wallpaper no longer waits for WezTerm to reload its config. In WSL (the desktop is Windows)
//! or without `$DISPLAY` nothing here runs, except the Windows Spotify (spicetify.exe, see [`spicetify`]). The original look (polybar colors, Plank theme, wallpaper) is
//! remembered the first time and comes back with `classic`.

use crate::color::{mix, rgb};
use crate::ctx::{CLASSIC, Ctx, read, trace, which, write, write_atomic};
use crate::install::detached;
use crate::palette::{load, variables};
use crate::template::Vars;
use anyhow::{Context, bail};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use toml::Value;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, CloseDown, ConnectionExt, CreateGCAux, ImageFormat,
    ImageOrder, PropMode,
};
use x11rb::wrapper::ConnectionExt as _;

const FRAMES: u32 = 12;
const FADE: Duration = Duration::from_millis(280);
const PLANK_THEMES: [&str; 2] = ["ThemeEngine-a", "ThemeEngine-b"];
const OB_THEMES: [&str; 2] = ["ThemeEngine-a", "ThemeEngine-b"];
const PLANK_KEY: &str = "/net/launchpad/plank/docks/dock1/theme";

/// Native Linux with an X server (in WSL `winhome` is the Windows profile, and the desktop is not ours).
pub fn enabled(ctx: &Ctx) -> bool {
    (std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) || in_niri())
        && ctx.winhome == ctx.home
        && !std::env::var_os("THEME_NO_DESKTOP").is_some_and(|v| !v.is_empty())
}

/// WSL with the Windows Spotify under spicetify (the `regolith` theme dir exists on the Windows side): the only
/// "desktop" part that runs in WSL.
fn wsl_spotify(ctx: &Ctx) -> bool {
    ctx.winhome != ctx.home
        && (spicetify_dir(ctx).is_dir() || ctx.winhome.join(".glzr/zebar/regolith").is_dir())
}

/// The spicetify `regolith` theme dir: `~/.config` on native Linux, `%APPDATA%` under the Windows profile in WSL.
fn spicetify_dir(ctx: &Ctx) -> PathBuf {
    if ctx.winhome != ctx.home {
        ctx.winhome
            .join("AppData/Roaming/spicetify/Themes/regolith")
    } else {
        ctx.home.join(".config/spicetify/Themes/regolith")
    }
}

/// The spicetify executable: the Windows one (default install under `%LOCALAPPDATA%`, absolute because WSL may not
/// have the Windows PATH) in WSL, the one in `PATH` on native Linux.
fn spicetify_bin(ctx: &Ctx) -> PathBuf {
    if ctx.winhome != ctx.home {
        let exe = ctx.winhome.join("AppData/Local/spicetify/spicetify.exe");
        if exe.is_file() {
            return exe;
        }
        return PathBuf::from("spicetify.exe");
    }
    PathBuf::from("spicetify")
}

/// Is Spotify open? In WSL it is the Windows process, so ask `tasklist.exe`.
fn spotify_running(ctx: &Ctx) -> bool {
    if ctx.winhome != ctx.home {
        return windows_running("Spotify.exe");
    }
    running("spotify")
}

/// Is the Windows process `image` running? (WSL does not always have the Windows PATH: absolute path.)
fn windows_running(image: &str) -> bool {
    Command::new("/mnt/c/Windows/System32/tasklist.exe")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/NH"])
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(image))
}

/// The Windows shell (WSL only): the Zebar sidebar's colors (`theme.css`, re-read live by the widget). Each is skipped when it is not set up on the Windows side.
fn windows_shell(ctx: &Ctx, v: &Vars) -> anyhow::Result<()> {
    let mut vars = v.clone();
    for k in ["bg", "bg_alt", "bg_deep"] {
        let (r, g, b) = crate::color::rgb(&col(v, k));
        vars.insert(format!("{k}_rgb"), Value::String(format!("{r}, {g}, {b}")));
    }
    let tpl = |name: &str| -> anyhow::Result<String> {
        crate::template::render(&read(ctx.root.join("templates").join(name))?, &vars)
    };
    let zebar = ctx.winhome.join(".glzr/zebar/regolith");
    if zebar.is_dir() {
        let css = tpl("zebar.css.tmpl")?;
        let file = zebar.join("theme.css");
        if read(&file).ok().as_deref() != Some(css.as_str()) {
            write(&file, css)?; // in place: Zebar hot-reloads on modify events
        }
    }
    Ok(())
}

/// Starts [`run`] detached, so the caller returns at once.
pub fn spawn(ctx: &Ctx, name: &str) {
    spawn_with(ctx, name, &["_desktop", name]);
}

/// Like [`spawn`], for a final choice (`theme set`): no wait for a newer request to supersede it.
pub fn spawn_now(ctx: &Ctx, name: &str) {
    spawn_with(ctx, name, &["_desktop", name, "--now"]);
}

fn spawn_with(ctx: &Ctx, _name: &str, args: &[&str]) {
    if enabled(ctx) || wsl_spotify(ctx) {
        if let Ok(exe) = std::env::current_exe() {
            detached(exe, args);
        }
    }
}

fn col(v: &Vars, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or("#000000")
        .to_string()
}

fn wallpaper_file(ctx: &Ctx, name: &str) -> PathBuf {
    ctx.root.join("wallpapers").join(format!("{name}.jpg"))
}

/// `key=value` lines of `build/.desktop-orig`: what the desktop looked like before the first theme.
fn originals(ctx: &Ctx) -> std::collections::HashMap<String, String> {
    std::fs::read_to_string(ctx.build.join(".desktop-orig"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .collect()
}

fn nitrogen_cfg(ctx: &Ctx) -> PathBuf {
    ctx.home.join(".config/nitrogen/bg-saved.cfg")
}

fn nitrogen_file(ctx: &Ctx) -> Option<String> {
    std::fs::read_to_string(nitrogen_cfg(ctx))
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("file=").map(String::from))
}

fn dconf_plank() -> Option<String> {
    let out = Command::new("dconf")
        .args(["read", PLANK_KEY])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_matches('\'')
        .to_string();
    (!s.is_empty()).then_some(s)
}

/// Records the original wallpaper, Plank and Openbox theme once, before we change anything. A key added
/// later (older installs) is filled in the first time it is missing, never overwritten.
fn remember_originals(ctx: &Ctx) -> anyhow::Result<()> {
    let known = originals(ctx);
    let file = ctx.build.join(".desktop-orig");
    let seen = file.exists();
    let mut text = std::fs::read_to_string(&file).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let mut changed = !seen;
    // the wallpaper and Plank were recorded since day one: only the first run knows their originals
    if !seen {
        if let Some(f) =
            nitrogen_file(ctx).filter(|f| !Path::new(f).starts_with(ctx.root.join("wallpapers")))
        {
            text.push_str(&format!("wallpaper={f}\n"));
        }
        if let Some(t) = dconf_plank().filter(|t| !PLANK_THEMES.contains(&t.as_str())) {
            text.push_str(&format!("plank={t}\n"));
        }
    }
    if !known.contains_key("openbox") {
        if let Some(t) = openbox_theme(ctx).filter(|t| !OB_THEMES.contains(&t.as_str())) {
            text.push_str(&format!("openbox={t}\n"));
            changed = true;
        }
    }
    if changed { write(&file, text) } else { Ok(()) }
}

fn proc_comm(pid: &str) -> String {
    std::fs::read_to_string(Path::new("/proc").join(pid).join("comm"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn running(comm: &str) -> bool {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter(|n| n.chars().all(|c| c.is_ascii_digit()))
        .any(|pid| proc_comm(&pid) == comm)
}

/// Directory of the running polybar's config (`polybar -c <dir>/config.ini`).
fn polybar_dir() -> Option<PathBuf> {
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let pid = entry.file_name().to_string_lossy().to_string();
        if !pid.chars().all(|c| c.is_ascii_digit()) || proc_comm(&pid) != "polybar" {
            continue;
        }
        let cmdline = std::fs::read(Path::new("/proc").join(&pid).join("cmdline")).ok()?;
        let args: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
        let pos = args.iter().position(|a| *a == b"-c")?;
        let cfg = String::from_utf8_lossy(args.get(pos + 1)?).to_string();
        return Path::new(&cfg).parent().map(Path::to_path_buf);
    }
    None
}

/// `#rrggbb` + 0..=255 alpha -> polybar's `#aarrggbb`.
fn argb(hex: &str, alpha: u8) -> String {
    format!("#{alpha:02x}{}", hex.trim_start_matches('#'))
}

fn polybar(ctx: &Ctx, name: &str, v: Option<&Vars>) -> anyhow::Result<()> {
    let Some(dir) = polybar_dir() else {
        return Ok(());
    };
    let colors = dir.join("colors.ini");
    let orig = dir.join("colors.ini.theme-orig");
    if !orig.exists() && colors.exists() {
        std::fs::copy(&colors, &orig)?;
    }
    let before = std::fs::read_to_string(&colors).unwrap_or_default();
    let after = match (v, name == CLASSIC) {
        (Some(v), false) => {
            let (bg, fg, dim) = (col(v, "bg"), col(v, "fg"), col(v, "dim"));
            let accent = col(v, "accent1");
            // glass: the bar and its pills are translucent, picom blurs what is behind them
            let pairs = [
                ("BACKGROUND", argb(&bg, 0xb8)),
                ("FOREGROUND", fg.clone()),
                ("ALTBACKGROUND", argb(&mix(&bg, &accent, 0.14), 0xd0)),
                ("ALTFOREGROUND", dim),
                ("ACCENT", accent),
            ]
            .into_iter()
            .chain(
                [
                    "BLACK", "RED", "GREEN", "YELLOW", "BLUE", "MAGENTA", "CYAN", "WHITE",
                ]
                .iter()
                .enumerate()
                .map(|(i, k)| (*k, col(v, &format!("ansi{i}")))),
            )
            .chain(
                [
                    "ALTBLACK",
                    "ALTRED",
                    "ALTGREEN",
                    "ALTYELLOW",
                    "ALTBLUE",
                    "ALTMAGENTA",
                    "ALTCYAN",
                    "ALTWHITE",
                ]
                .iter()
                .enumerate()
                .map(|(i, k)| (*k, col(v, &format!("bright{i}")))),
            );
            let mut text = read(&orig).unwrap_or_else(|_| before.clone());
            for (key, val) in pairs {
                text = Regex::new(&format!(r"(?m)^{key} = .*$"))?
                    .replace_all(&text, regex::NoExpand(&format!("{key} = {val}")))
                    .into_owned();
            }
            text
        }
        _ => read(&orig).unwrap_or(before.clone()),
    };
    if after != before {
        write(&colors, after)?;
        // polybar only reads colors at start-up (no IPC enabled in this setup): relaunch it
        let launch = dir.join("launch.sh");
        if launch.exists() {
            detached("bash", &[&launch.to_string_lossy()]);
        }
    }
    let _ = ctx;
    Ok(())
}

fn plank_rgba(hex: &str, alpha: u8) -> String {
    let (r, g, b) = rgb(hex);
    format!("{r};;{g};;{b};;{alpha}")
}

fn plank(ctx: &Ctx, name: &str, v: Option<&Vars>) -> anyhow::Result<()> {
    if which("dconf").is_none() || !running("plank") {
        return Ok(());
    }
    let current = dconf_plank().unwrap_or_default();
    let target = match (v, name == CLASSIC) {
        (Some(v), false) => {
            // alternate between two theme names so Plank always sees a change and reloads
            let next = if current == PLANK_THEMES[0] {
                PLANK_THEMES[1]
            } else {
                PLANK_THEMES[0]
            };
            let (bg, accent) = (col(v, "bg"), col(v, "accent1"));
            let text = format!(
                "[PlankTheme]\nTopRoundness=6\nBottomRoundness=0\nLineWidth=1\nOuterStrokeColor={}\nFillStartColor={}\nFillEndColor={}\nInnerStrokeColor={}\n\n\
                 [PlankDockTheme]\nTopPadding=-12\nBottomPadding=2\n",
                plank_rgba(&accent, 0x70),
                plank_rgba(&mix(&bg, &accent, 0.10), 0xb0),
                plank_rgba(&bg, 0xb0),
                plank_rgba(&accent, 0x28),
            );
            write(
                ctx.home
                    .join(format!(".local/share/plank/themes/{next}/dock.theme")),
                text,
            )?;
            next.to_string()
        }
        _ => match originals(ctx).get("plank") {
            Some(t) => t.clone(),
            None => return Ok(()),
        },
    };
    if target != current {
        Command::new("dconf")
            .args(["write", PLANK_KEY, &format!("'{target}'")])
            .stderr(Stdio::null())
            .status()?;
    }
    Ok(())
}

fn openbox_rc(ctx: &Ctx) -> PathBuf {
    ctx.home.join(".config/openbox/rc.xml")
}

static OB_NAME: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"(?s)(<theme>\s*<name>)([^<]*)(</name>)").expect("openbox theme regex")
});

/// Name of the Openbox theme in `rc.xml`.
fn openbox_theme(ctx: &Ctx) -> Option<String> {
    let text = std::fs::read_to_string(openbox_rc(ctx)).ok()?;
    OB_NAME.captures(&text).map(|c| c[2].to_string())
}

/// `themerc` of an installed Openbox theme (user dir first, then the system ones).
fn openbox_base(ctx: &Ctx, theme: &str) -> Option<String> {
    [
        ctx.home.join(".local/share/themes"),
        ctx.home.join(".themes"),
        PathBuf::from("/usr/share/themes"),
    ]
    .iter()
    .find_map(|d| std::fs::read_to_string(d.join(theme).join("openbox-3/themerc")).ok())
}

/// Colors of the stock Archcraft `OB-Arc-Dark` themerc -> palette colors. The whole file is rewritten in
/// one pass over its `#rrggbb` values, so a replaced color is never replaced again.
fn openbox_colors(v: &Vars) -> std::collections::HashMap<&'static str, String> {
    let (bg, fg, dim, accent) = (col(v, "bg"), col(v, "fg"), col(v, "dim"), col(v, "accent1"));
    [
        ("#2F343F", mix(&bg, &fg, 0.06)),
        ("#383C4A", mix(&bg, &fg, 0.12)),
        ("#444A58", mix(&bg, &fg, 0.20)),
        ("#B5BCC9", fg),
        ("#7F8898", dim),
        ("#5294E2", accent),
        ("#FFFFFF", bg),
        ("#CC575D", col(v, "ansi1")),
        ("#BE3841", mix(&col(v, "ansi1"), &col(v, "bg"), 0.30)),
        ("#D7787D", col(v, "bright1")),
        ("#F13039", col(v, "bright1")),
    ]
    .into_iter()
    .collect()
}

/// Window decorations, menus and OSD follow the theme: a generated Openbox theme (alternating two names so
/// `--reconfigure` always sees a change) selected in `rc.xml`; `classic` puts the original name back.
fn openbox(ctx: &Ctx, name: &str, v: Option<&Vars>) -> anyhow::Result<()> {
    if which("openbox").is_none() || !running("openbox") {
        return Ok(());
    }
    let rc = openbox_rc(ctx);
    let Some(current) = openbox_theme(ctx) else {
        return Ok(());
    };
    let orig = originals(ctx).get("openbox").cloned();
    let target = match (v, name == CLASSIC) {
        (Some(v), false) => {
            let Some(base) = openbox_base(ctx, orig.as_deref().unwrap_or(&current)) else {
                return Ok(());
            };
            let map = openbox_colors(v);
            let hex = Regex::new(r"#[0-9a-fA-F]{6}")?;
            let text = hex
                .replace_all(&base, |c: &regex::Captures| {
                    map.get(c[0].to_uppercase().as_str())
                        .cloned()
                        .unwrap_or_else(|| c[0].to_string())
                })
                .into_owned();
            let next = if current == OB_THEMES[0] {
                OB_THEMES[1]
            } else {
                OB_THEMES[0]
            };
            write(
                ctx.home
                    .join(format!(".local/share/themes/{next}/openbox-3/themerc")),
                text,
            )?;
            next.to_string()
        }
        _ => match orig {
            Some(t) => t,
            None => return Ok(()),
        },
    };
    if target != current {
        let xml = read(&rc)?;
        write(
            &rc,
            OB_NAME
                .replace(&xml, |c: &regex::Captures| {
                    format!("{}{target}{}", &c[1], &c[3])
                })
                .into_owned(),
        )?;
        Command::new("openbox")
            .arg("--reconfigure")
            .stderr(Stdio::null())
            .status()?;
    }
    Ok(())
}

/// Running inside a niri session (Wayland): the X11 pieces below do not apply, niri has its own.
fn in_niri() -> bool {
    std::env::var_os("NIRI_SOCKET").is_some_and(|s| !s.is_empty())
}

/// niri: window colors come from `~/.config/niri/theme.kdl` (included by the main config; niri reloads it by
/// itself). The focus ring is off because it shows through transparent windows (WezTerm glass): the border
/// carries the accent instead. Only writes when the niri config dir exists.
fn niri(ctx: &Ctx, name: &str, v: Option<&Vars>) -> anyhow::Result<()> {
    let dir = ctx.home.join(".config/niri");
    if !dir.is_dir() {
        return Ok(());
    }
    let text = match (v, name == CLASSIC) {
        (Some(v), false) => format!(
            "// generated by `theme` ({name}); do not edit, included at the end of config.kdl\nlayout {{\n    background-color \"{bg}\"\n    focus-ring {{\n        off\n    }}\n    border {{\n        on\n        width 2\n        active-color \"{accent}\"\n        inactive-color \"{line}\"\n        urgent-color \"{red}\"\n    }}\n    insert-hint {{\n        color \"{accent}80\"\n    }}\n}}\n\noverview {{\n    backdrop-color \"{deep}\"\n}}\n",
            bg = col(v, "bg"),
            accent = col(v, "accent1"),
            line = col(v, "line"),
            red = col(v, "red"),
            deep = col(v, "bg_deep"),
        ),
        _ => "// classic: niri defaults\n".to_string(),
    };
    let file = dir.join("theme.kdl");
    if read(&file).ok().as_deref() != Some(text.as_str()) {
        write_atomic(&file, text)?;
    }
    Ok(())
}

/// Noctalia (Wayland shell: bar, launcher, notifications, lock, wallpaper): the active palette becomes a custom
/// palette `~/.config/noctalia/palettes/regolith-{a,b}.json`. Two alternating names, so the shell always sees a new
/// palette and reloads it; `noctalia msg color-scheme-set` selects it. Needs the shell to be running.
fn noctalia(ctx: &Ctx, v: &Vars) -> anyhow::Result<()> {
    if !running("noctalia") {
        return Ok(());
    }
    let dir = ctx.home.join(".config/noctalia/palettes");
    let last_file = ctx.build.join(".noctalia-palette");
    let last = std::fs::read_to_string(&last_file).unwrap_or_default();
    let next = if last.trim() == "regolith-a" {
        "regolith-b"
    } else {
        "regolith-a"
    };
    let c = |k: &str| col(v, k);
    // format 1 (no "version", `m` + CamelCase keys): in Noctalia 5.4.1 the format 2 `on_*` roles come out
    // near-black whatever the file says, which left text unreadable across the shell (bar, panels, menus)
    let json = format!(
        r##"{{
  "dark": {{
    "mPrimary": "{accent1}", "mOnPrimary": "{bg}",
    "mSecondary": "{accent2}", "mOnSecondary": "{bg}",
    "mTertiary": "{magenta}", "mOnTertiary": "{bg}",
    "mError": "{red}", "mOnError": "{bg}",
    "mSurface": "{bg}", "mOnSurface": "{fg}", "mSurfaceVariant": "{bg_alt}", "mOnSurfaceVariant": "{subtle}",
    "mOutline": "{line}", "mShadow": "{deep}",
    "mHover": "{sel}", "mOnHover": "{sel_fg}",
    "terminal": {{
      "background": "{bg}", "foreground": "{fg}", "cursor": "{accent1}", "cursorText": "{bg}",
      "selectionBg": "{sel}", "selectionFg": "{sel_fg}",
      "normal": {{ "black": "{n0}", "red": "{n1}", "green": "{n2}", "yellow": "{n3}", "blue": "{n4}", "magenta": "{n5}", "cyan": "{n6}", "white": "{n7}" }},
      "bright": {{ "black": "{b0}", "red": "{b1}", "green": "{b2}", "yellow": "{b3}", "blue": "{b4}", "magenta": "{b5}", "cyan": "{b6}", "white": "{b7}" }}
    }}
  }}
}}
"##,
        accent1 = c("accent1"),
        accent2 = c("accent2"),
        bg = c("bg"),
        magenta = c("magenta"),
        red = c("red"),
        fg = c("fg"),
        subtle = c("subtle"),
        bg_alt = c("bg_alt"),
        line = c("line"),
        deep = c("bg_deep"),
        sel = c("sel"),
        sel_fg = c("sel_fg"),
        n0 = c("ansi0"),
        n1 = c("ansi1"),
        n2 = c("ansi2"),
        n3 = c("ansi3"),
        n4 = c("ansi4"),
        n5 = c("ansi5"),
        n6 = c("ansi6"),
        n7 = c("ansi7"),
        b0 = c("bright0"),
        b1 = c("bright1"),
        b2 = c("bright2"),
        b3 = c("bright3"),
        b4 = c("bright4"),
        b5 = c("bright5"),
        b6 = c("bright6"),
        b7 = c("bright7"),
    );
    write_atomic(dir.join(format!("{next}.json")), json)?;
    // the mode stays automatic: colors come from the palette alone
    let toml = "# generated by `theme`: the palette itself is palettes/regolith-*.json\n[theme]\nmode = \"auto\"\n";
    write_atomic(ctx.home.join(".config/noctalia/regolith-theme.toml"), toml)?;
    let _ = write(&last_file, next);
    let _ = Command::new("noctalia")
        .args(["msg", "color-scheme-set", "custom", next])
        .stderr(Stdio::null())
        .status();
    Ok(())
}

/// Spicetify color keys and the palette variable each one takes (`color.ini` and the live injection share this).
const SPICE_COLORS: [(&str, &str); 24] = [
    ("text", "fg"),
    ("subtext", "subtle"),
    ("main", "bg"),
    ("main-elevated", "bg_alt"),
    ("highlight", "line"),
    ("highlight-elevated", "sel"),
    ("sidebar", "bg_deep"),
    ("player", "bg_deep"),
    ("card", "bg_alt"),
    ("shadow", "bg_deep"),
    ("selected-row", "sel_fg"),
    ("button", "accent1"),
    ("button-active", "accent2"),
    ("button-disabled", "dim"),
    ("tab-active", "sel"),
    ("notification", "accent1"),
    ("notification-error", "red"),
    ("misc", "dim"),
    // the ANSI accents, free for `user.css` as `--spice-<name>` / `--spice-rgb-<name>`
    ("red", "red"),
    ("green", "green"),
    ("yellow", "yellow"),
    ("blue", "blue"),
    ("magenta", "magenta"),
    ("cyan", "cyan"),
];

/// Spotify through spicetify: the active palette becomes the `regolith` color scheme of the `regolith` spicetify
/// theme (`~/.config/spicetify/Themes/regolith/color.ini`). Writing the file is always safe; `spicetify apply`
/// restarts Spotify, so with Spotify open it runs `spicetify refresh` (keeps the files in sync for the next start)
/// and then fades the new colors into the open window (`spotify_fade`, before `refresh`).
/// No-op when the spicetify theme dir does not exist.
fn spicetify(ctx: &Ctx, v: &Vars) -> anyhow::Result<()> {
    let dir = spicetify_dir(ctx);
    if !dir.is_dir() {
        return Ok(());
    }
    let colors: Vec<(&str, String)> = SPICE_COLORS
        .iter()
        .map(|(k, p)| (*k, col(v, p).trim_start_matches('#').to_string()))
        .collect();
    let mut ini = String::from(
        "; generated by `theme`: do not edit, the palette itself is palettes/<name>.toml\n[regolith]\n",
    );
    for (k, hex) in &colors {
        ini.push_str(&format!("{k} = {hex}\n"));
    }
    let file = dir.join("color.ini");
    if read(&file).ok().as_deref() == Some(ini.as_str()) {
        return Ok(());
    }
    write_atomic(&file, ini)?;
    // open Spotify (started with --remote-debugging-port, see spotify_launch_flags) is repainted in place;
    // closed Spotify gets a plain `apply`, which has nothing to restart
    let open = spotify_running(ctx);
    if open {
        // paint first; `refresh` only keeps the files in sync for the next Spotify start
        spotify_fade(&colors);
    }
    let _ = Command::new(spicetify_bin(ctx))
        .args([if open { "refresh" } else { "apply" }, "--quiet"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Ok(())
}

/// `r,g,b` of a `rrggbb` hex string, the format of Spotify's `--spice-rgb-*` variables.
fn hex_rgb(hex: &str) -> String {
    let n = u32::from_str_radix(hex, 16).unwrap_or(0);
    format!("{},{},{}", (n >> 16) & 255, (n >> 8) & 255, n & 255)
}

/// Fades the new colors into the open Spotify window without reloading it: sets the `--spice-*` variables on the
/// page root through a View Transition (0.35 s crossfade). The script goes through the
/// local debug port (127.0.0.1:9222) with a minimal WebSocket client (std only): handshake, then one masked
/// `Runtime.evaluate` text frame. Best effort: any failure is ignored.
fn spotify_fade(colors: &[(&str, String)]) {
    use std::io::{Read, Write};
    const PORT: &str = "127.0.0.1:9222";
    let entries: Vec<String> = colors
        .iter()
        .map(|(k, hex)| format!("['{k}','{hex}','{}']", hex_rgb(hex)))
        .collect();
    // View Transitions (Chromium) crossfades a GPU snapshot of the window; a `transition` on `*` across ~5000
    // elements froze the Spotify page for ~4 s
    let script = format!(
        "(()=>{{const d=document,r=d.documentElement;const set=()=>{{[{}].forEach(([k,h,c])=>{{r.style.setProperty('--spice-'+k,'#'+h);r.style.setProperty('--spice-rgb-'+k,c)}})}};if(d.startViewTransition){{const t=d.createElement('style');t.textContent='::view-transition-group(root){{animation-duration:.35s}}';d.head.appendChild(t);d.startViewTransition(set).finished.finally(()=>t.remove())}}else set()}})()",
        entries.join(",")
    );
    let payload = format!(
        r#"{{"id":1,"method":"Runtime.evaluate","params":{{"expression":"{}"}}}}"#,
        script.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let Ok(out) = Command::new("curl")
        .args(["-s", "-m", "2", &format!("http://{PORT}/json")])
        .stderr(Stdio::null())
        .output()
    else {
        return;
    };
    let body = String::from_utf8_lossy(&out.stdout);
    let Some(start) = body.find("/devtools/page/") else {
        return;
    };
    let path: String = body[start..].chars().take_while(|c| *c != '"').collect();
    let Ok(mut s) = std::net::TcpStream::connect(PORT) else {
        return;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {PORT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    if s.write_all(req.as_bytes()).is_err() {
        return;
    }
    let mut buf = [0u8; 512];
    match s.read(&mut buf) {
        Ok(n) if buf[..n].starts_with(b"HTTP/1.1 101") => {}
        _ => return,
    }
    // client frames must be masked; an all-zero mask key is valid and leaves the payload as is
    let len = payload.len();
    let mut frame = vec![0x81];
    if len < 126 {
        frame.push(0x80 | len as u8);
    } else {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    }
    frame.extend_from_slice(&[0, 0, 0, 0]);
    frame.extend_from_slice(payload.as_bytes());
    if s.write_all(&frame).is_ok() {
        let _ = s.read(&mut buf);
    }
}

/// niri wallpaper: swaybg is a plain layer-shell client, so the new one starts first and the old ones go after it.
fn niri_wallpaper(ctx: &Ctx, name: &str) {
    let file = if name == CLASSIC {
        originals(ctx).get("wallpaper").map(PathBuf::from)
    } else {
        Some(wallpaper_file(ctx, name))
    };
    let Some(file) = file.filter(|f| f.exists()) else {
        return;
    };
    let old: Vec<String> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter(|n| n.chars().all(|c| c.is_ascii_digit()) && proc_comm(n) == "swaybg")
        .collect();
    let Some(path) = file.to_str() else { return };
    if running("noctalia") {
        let _ = Command::new("noctalia")
            .args(["msg", "wallpaper-set", path])
            .stderr(Stdio::null())
            .status();
        return;
    }
    detached("swaybg", &["-i", path, "-m", "fill"]);
    std::thread::sleep(Duration::from_millis(400));
    for pid in old {
        let _ = Command::new("kill").arg(pid).stderr(Stdio::null()).status();
    }
}

/// rofi (glass: the background colors carry alpha, picom blurs what is behind): its launcher/runner/menus all import `shared/colors.rasi`, read at every launch (no reload).
fn rofi(ctx: &Ctx, name: &str, v: Option<&Vars>) -> anyhow::Result<()> {
    let colors = ctx
        .home
        .join(".config/openbox/themes/default/rofi/shared/colors.rasi");
    if !colors.exists() {
        return Ok(());
    }
    let orig = colors.with_extension("rasi.theme-orig");
    if !orig.exists() {
        std::fs::copy(&colors, &orig)?;
    }
    let text = match (v, name == CLASSIC) {
        (Some(v), false) => {
            let (bg, accent) = (col(v, "bg"), col(v, "accent1"));
            format!(
                "/* generated by `theme` ({name}); the original is colors.rasi.theme-orig */\n\n* {{\n    background:     {bg}d4;\n    background-alt: {}e0;\n    foreground:     {};\n    selected:       {accent};\n    active:         {};\n    urgent:         {};\n}}\n",
                mix(&bg, &accent, 0.14),
                col(v, "fg"),
                col(v, "ansi2"),
                col(v, "ansi1"),
            )
        }
        _ => read(&orig)?,
    };
    if read(&colors).ok().as_deref() != Some(text.as_str()) {
        write(&colors, text)?;
    }
    Ok(())
}

/// A decoded wallpaper as BGRX bytes, scaled to cover `w`x`h` (zoom-fill).
fn load_bgrx(path: &Path, w: u32, h: u32) -> anyhow::Result<Vec<u8>> {
    let img = image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()
        .with_context(|| format!("lendo {}", path.display()))?
        .to_rgb8();
    let (iw, ih) = img.dimensions();
    let img = if (iw, ih) == (w, h) {
        img
    } else {
        let scale = (w as f64 / iw as f64).max(h as f64 / ih as f64);
        let (sw, sh) = (
            ((iw as f64 * scale).ceil() as u32).max(w),
            ((ih as f64 * scale).ceil() as u32).max(h),
        );
        let big = image::imageops::resize(&img, sw, sh, image::imageops::FilterType::Triangle);
        image::imageops::crop_imm(&big, (sw - w) / 2, (sh - h) / 2, w, h).to_image()
    };
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for p in img.pixels() {
        out.extend_from_slice(&[p[2], p[1], p[0], 0]);
    }
    Ok(out)
}

/// Sets the root window's background pixmap, crossfading `from` -> `to` when there is a `from`.
/// `still_current` is asked between frames, so a newer switch aborts this one.
fn set_root(
    from: Option<&Path>,
    to: &Path,
    still_current: &dyn Fn() -> bool,
) -> anyhow::Result<()> {
    let (conn, screen_num) = x11rb::connect(None).context("sem servidor X")?;
    let setup = conn.setup();
    let screen = &setup.roots[screen_num];
    let (root, depth, w, h) = (
        screen.root,
        screen.root_depth,
        screen.width_in_pixels,
        screen.height_in_pixels,
    );
    let format = setup
        .pixmap_formats
        .iter()
        .find(|f| f.depth == depth)
        .context("formato de pixmap")?;
    if format.bits_per_pixel != 32 || setup.image_byte_order != ImageOrder::LSB_FIRST {
        bail!(
            "formato de pixel não suportado ({} bpp)",
            format.bits_per_pixel
        );
    }
    let target = load_bgrx(to, w as u32, h as u32)?;
    let source = match from {
        Some(f) => load_bgrx(f, w as u32, h as u32).ok(),
        None => None,
    };

    let atom = |n: &str| -> anyhow::Result<u32> {
        Ok(conn.intern_atom(false, n.as_bytes())?.reply()?.atom)
    };
    let (xroot, eset) = (atom("_XROOTPMAP_ID")?, atom("ESETROOT_PMAP_ID")?);
    let prop = |a: u32| -> Option<u32> {
        conn.get_property(false, root, a, AtomEnum::PIXMAP, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    };
    let old = prop(xroot).filter(|p| Some(*p) == prop(eset));

    let rows_per_req = ((conn.maximum_request_bytes().saturating_sub(64)) / (w as usize * 4))
        .clamp(1, h as usize) as u16;
    let debug = std::env::var_os("THEME_DESKTOP_DEBUG").is_some_and(|v| !v.is_empty());

    // Every frame is a new pixmap announced through `_XROOTPMAP_ID`: compositors (picom) only re-read the
    // wallpaper when that property changes, so repainting one pixmap in place would not show up on screen.
    let mut shown: Option<u32> = None;
    let mut present = |data: &[u8]| -> anyhow::Result<()> {
        let pixmap = conn.generate_id()?;
        conn.create_pixmap(depth, pixmap, root, w, h)?;
        let gc = conn.generate_id()?;
        conn.create_gc(gc, pixmap, &CreateGCAux::new())?;
        let mut y = 0u16;
        while y < h {
            let rows = rows_per_req.min(h - y);
            let (a, b) = (
                y as usize * w as usize * 4,
                (y + rows) as usize * w as usize * 4,
            );
            conn.put_image(
                ImageFormat::Z_PIXMAP,
                pixmap,
                gc,
                w,
                rows,
                0,
                y as i16,
                0,
                depth,
                &data[a..b],
            )?;
            y += rows;
        }
        conn.free_gc(gc)?;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().background_pixmap(pixmap),
        )?;
        for a in [xroot, eset] {
            conn.change_property32(PropMode::REPLACE, root, a, AtomEnum::PIXMAP, &[pixmap])?;
        }
        conn.clear_area(false, root, 0, 0, 0, 0)?;
        conn.flush()?;
        if let Some(prev) = shown.replace(pixmap) {
            conn.free_pixmap(prev)?;
        }
        Ok(())
    };

    // the first frame is the old wallpaper (or the new one when there is nothing to fade from)
    present(source.as_deref().unwrap_or(&target))?;
    if let Some(src) = &source {
        let start = Instant::now();
        let mut frame = vec![0u8; target.len()];
        for i in 1..=FRAMES {
            if !still_current() {
                break;
            }
            let t = i as f32 / FRAMES as f32;
            let e = t * t * (3.0 - 2.0 * t); // smoothstep
            for ((o, a), b) in frame.iter_mut().zip(src).zip(&target) {
                *o = (*a as f32 + (*b as f32 - *a as f32) * e) as u8;
            }
            present(&frame)?;
            if debug {
                eprintln!(
                    "frame {i:>2}/{FRAMES} t+{:>3}ms mistura={:.0}%",
                    start.elapsed().as_millis(),
                    e * 100.0
                );
            }
            let due = FADE.mul_f32(t);
            if let Some(wait) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(wait);
            }
        }
    }
    // the last pixmap outlives this process; whatever the previous wallpaper setter left is released
    conn.set_close_down_mode(CloseDown::RETAIN_PERMANENT)?;
    if let Some(old) = old {
        conn.kill_client(old)?;
    }
    conn.flush()?;
    conn.get_input_focus()?.reply()?; // round-trip: everything above reached the server
    Ok(())
}

fn wallpaper(
    ctx: &Ctx,
    name: &str,
    last: Option<&str>,
    still_current: &dyn Fn() -> bool,
) -> anyhow::Result<()> {
    let orig = originals(ctx).get("wallpaper").map(PathBuf::from);
    let path_of = |n: &str| -> Option<PathBuf> {
        if n == CLASSIC {
            orig.clone()
        } else {
            Some(wallpaper_file(ctx, n)).filter(|p| p.exists())
        }
    };
    let Some(to) = path_of(name) else {
        return Ok(());
    };
    let from = last.and_then(path_of);
    let is_jpeg = |p: &Path| p.extension().is_some_and(|e| e == "jpg" || e == "jpeg");
    let ours = is_jpeg(&to) && from.as_deref().is_none_or(is_jpeg);
    let done = ours && set_root(from.as_deref(), &to, still_current).is_ok();
    if !done {
        // not a JPEG (the original wallpaper may be a PNG) or no X protocol path: let nitrogen do it, no fade
        let _ = Command::new("nitrogen")
            .args(["--set-zoom-fill", "--save"])
            .arg(&to)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else if ctx.home.join(".config/nitrogen").exists() {
        // keep nitrogen's saved choice in sync, so `nitrogen --restore` at login brings back this wallpaper
        write(
            nitrogen_cfg(ctx),
            format!("[xin_-1]\nfile={}\nmode=5\nbgcolor=#000000\n", to.display()),
        )?;
    }
    Ok(())
}

/// Applies the desktop for theme `name`: polybar, Plank, Openbox and rofi right away, then the wallpaper crossfade.
pub fn run(ctx: &Ctx, name: &str, now: bool) -> anyhow::Result<()> {
    if !enabled(ctx) {
        // WSL: no desktop of ours, but the Windows Spotify follows the theme
        if wsl_spotify(ctx) && name != CLASSIC {
            let v = variables(&load(ctx, name)?)?;
            let _ = windows_shell(ctx, &v);
            spicetify(ctx, &v)?;
        }
        return Ok(());
    }
    remember_originals(ctx)?;
    // the newest request wins: older runs stop at their next frame
    let target_file = ctx.build.join(".desktop-target");
    let stamp = format!("{name} {:?}", std::time::SystemTime::now());
    write(&target_file, &stamp)?;
    let still_current = || std::fs::read_to_string(&target_file).is_ok_and(|t| t == stamp);

    let v = if name == CLASSIC {
        None
    } else {
        Some(variables(&load(ctx, name)?)?)
    };
    let _ = polybar(ctx, name, v.as_ref());
    let _ = plank(ctx, name, v.as_ref());
    let _ = openbox(ctx, name, v.as_ref());
    let _ = rofi(ctx, name, v.as_ref());
    trace("desktop: polybar/plank/openbox/rofi");
    if in_niri() {
        // cycling themes fast starts one run per step: the newest request wins, older ones stop before touching
        // niri, Noctalia or the wallpaper, so those never end up in different themes
        // (a final `theme set` has nothing to wait for; browsing waits a moment for the next step)
        if !now {
            std::thread::sleep(Duration::from_millis(120));
            if !still_current() {
                return Ok(());
            }
        }
        // Spotify runs alongside niri and Noctalia (not after them), so the three finish together
        std::thread::scope(|scope| {
            if let Some(v) = v.as_ref() {
                scope.spawn(move || {
                    let _ = spicetify(ctx, v);
                    trace("desktop: spicetify");
                });
            }
            let _ = niri(ctx, name, v.as_ref());
            trace("desktop: niri");
            if let Some(v) = v.as_ref() {
                let _ = noctalia(ctx, v);
                trace("desktop: noctalia");
            }
            // the wallpaper goes in parallel with the colors: it was the slowest visible step, queued after them
            scope.spawn(|| {
                if still_current() {
                    niri_wallpaper(ctx, name);
                    trace("desktop: wallpaper");
                }
            });
        });
        if still_current() {
            write(ctx.build.join(".desktop-last"), name)?;
        }
        return Ok(());
    }
    let last_file = ctx.build.join(".desktop-last");
    let last = std::fs::read_to_string(&last_file).ok();
    wallpaper(
        ctx,
        name,
        last.as_deref().filter(|l| *l != name),
        &still_current,
    )?;
    if still_current() {
        write(&last_file, name)?;
    }
    Ok(())
}
