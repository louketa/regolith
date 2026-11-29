//! Generators: every file `theme build` writes into `build/<theme>/`.

use crate::color::{hex_rgb, mix, rgb_to_hsv};
use crate::ctx::{Ctx, read, which, write};
use crate::lua::Lua;
use crate::palette::{Keys, feature, feature_on, label, variables};
use crate::template::{Vars, render, truthy};
use std::path::Path;
use toml::{Table, Value};

/// Runs every generator for palette `p` into `out`.
pub fn all(ctx: &Ctx, p: &Table, out: &Path) -> anyhow::Result<()> {
    let v = variables(p)?;
    tmux(ctx, &v, out)?;
    wezterm(p, &v, out)?;
    nvim(p, out)?;
    zsh(ctx, p, &v, out)?;
    neko(p, out)?;
    env(p, out)?;
    files(ctx, p, &v, out)?;
    claude(p, &v, out)?;
    wttr(p, out)?;
    vscode(p, out)?;
    Ok(())
}

fn template(ctx: &Ctx, name: &str, v: &Vars) -> anyhow::Result<String> {
    render(&read(ctx.root.join("templates").join(name))?, v)
}

fn name_of(p: &Table) -> String {
    p.get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn tmux(ctx: &Ctx, v: &Vars, out: &Path) -> anyhow::Result<()> {
    write(out.join("tmux.conf"), template(ctx, "tmux.conf.tmpl", v)?)
}

pub fn wezterm(p: &Table, v: &Vars, out: &Path) -> anyhow::Result<()> {
    let c = Keys::new(p, "colors");
    let tb = Keys::new(p, "tabbar");
    let f = p
        .get("features")
        .and_then(Value::as_table)
        .cloned()
        .unwrap_or_default();
    let glass = truthy(f.get("glass"));
    let pick = |glass_on: bool, a: String, b: String| if glass_on { a } else { b };

    let tab = |bg: String, fg: String| {
        Lua::dict([("bg_color", Lua::Str(bg)), ("fg_color", Lua::Str(fg))])
    };
    let mut active = tab(tb.at("active_bg"), tb.at("active_fg"));
    if glass {
        active.insert("intensity", Lua::str("Bold"));
    }
    let tab_bar = Lua::dict([
        ("background", Lua::Str(tb.at("bg"))),
        ("active_tab", active),
        (
            "inactive_tab",
            tab(tb.at("inactive_bg"), tb.at("inactive_fg")),
        ),
        (
            "inactive_tab_hover",
            tab(tb.at("hover_bg"), tb.at("hover_fg")),
        ),
        ("new_tab", tab(tb.at("inactive_bg"), tb.at("inactive_fg"))),
        ("new_tab_hover", tab(tb.at("hover_bg"), tb.at("hover_fg"))),
    ]);
    let scheme = Lua::dict([
        ("foreground", Lua::Str(c.at("fg"))),
        ("background", Lua::Str(c.at("bg"))),
        ("cursor_bg", Lua::Str(c.at("accent1"))),
        ("cursor_fg", Lua::Str(c.at("bg"))),
        ("cursor_border", Lua::Str(c.at("accent1"))),
        ("selection_fg", Lua::Str(c.at("sel_fg"))),
        ("selection_bg", Lua::Str(c.at("sel"))),
        ("scrollbar_thumb", Lua::Str(c.at("line"))),
        (
            "split",
            Lua::Str(pick(glass, c.at("accent1"), c.at("line"))),
        ),
        (
            "ansi",
            Lua::List(c.list("ansi").into_iter().map(Lua::Str).collect()),
        ),
        (
            "brights",
            Lua::List(c.list("brights").into_iter().map(Lua::Str).collect()),
        ),
        ("tab_bar", tab_bar),
    ]);

    let (bar, fg) = (tb.at("bg"), tb.at("inactive_fg"));
    let mut frame = Lua::dict([
        ("active_titlebar_bg", Lua::Str(bar.clone())),
        ("inactive_titlebar_bg", Lua::Str(bar.clone())),
        ("active_titlebar_fg", Lua::Str(fg.clone())),
        ("inactive_titlebar_fg", Lua::Str(fg.clone())),
        ("inactive_titlebar_border_bottom", Lua::Str(bar.clone())),
        ("active_titlebar_border_bottom", Lua::Str(bar.clone())),
        ("button_fg", Lua::Str(fg)),
        ("button_bg", Lua::Str(bar)),
        ("button_hover_fg", Lua::Str(c.nth("ansi", 6))),
        ("button_hover_bg", Lua::Str(c.at("bg"))),
    ]);
    if let Some(Value::Table(fr)) = f.get("frame") {
        let wrapper = Table::from_iter([("frame".to_string(), Value::Table(fr.clone()))]);
        let fr_keys = Keys::new(&wrapper, "frame");
        for (k, v) in [
            ("border_left_width", "1px"),
            ("border_right_width", "1px"),
            ("border_bottom_height", "1px"),
            ("border_top_height", "1px"),
        ] {
            frame.insert(k, Lua::str(v));
        }
        frame.insert("border_left_color", Lua::Str(fr_keys.at("left")));
        frame.insert("border_right_color", Lua::Str(fr_keys.at("right")));
        frame.insert("border_bottom_color", Lua::Str(fr_keys.at("bottom")));
        frame.insert("border_top_color", Lua::Str(fr_keys.at("top")));
        fr_keys.finish()?;
    }

    let color_of = |hex: String| Lua::dict([("Color", Lua::Str(hex))]);
    let extras = Lua::dict([
        ("visual_bell", Lua::Str(c.at("accent1"))),
        ("compose_cursor", Lua::Str(c.at("yellow"))),
        ("copy_mode_active_highlight_bg", color_of(c.at("accent1"))),
        ("copy_mode_active_highlight_fg", color_of(c.at("bg"))),
        ("copy_mode_inactive_highlight_bg", color_of(c.at("sel"))),
        ("copy_mode_inactive_highlight_fg", color_of(c.at("sel_fg"))),
        ("quick_select_label_bg", color_of(c.at("accent1"))),
        ("quick_select_label_fg", color_of(c.at("bg"))),
        ("quick_select_match_bg", color_of(c.at("accent2"))),
        ("quick_select_match_fg", color_of(c.at("bg"))),
    ]);
    const WANTED: [&str; 7] = [
        "glass",
        "opacity",
        "fancy_tabs",
        "padding",
        "font_size",
        "line_height",
        "cursor",
    ];
    let features = Lua::Dict(
        f.iter()
            .filter(|(k, _)| WANTED.contains(&k.as_str()))
            .map(|(k, x)| (k.clone(), Lua::from_toml(x)))
            .collect(),
    );
    let data = Lua::dict([
        ("name", Lua::Str(name_of(p))),
        (
            "label",
            Lua::Str(
                v.get("label")
                    .map(crate::template::py_str)
                    .unwrap_or_default(),
            ),
        ),
        ("scheme", scheme),
        ("frame", frame),
        ("extras", extras),
        ("features", features),
        ("accent1", Lua::Str(c.at("accent1"))),
        ("accent2", Lua::Str(c.at("accent2"))),
        (
            "palette_ui",
            Lua::dict([
                ("bg_alt", Lua::Str(c.at("bg_alt"))),
                ("accent2", Lua::Str(c.at("accent2"))),
            ]),
        ),
    ]);
    c.finish()?;
    tb.finish()?;
    let text = format!(
        "-- gerado por `theme` — não edite à mão (palettes/{}.toml)\nreturn {}\n",
        name_of(p),
        data.render()
    );
    write(out.join("wezterm.lua"), text)
}

fn nvim(p: &Table, out: &Path) -> anyhow::Result<()> {
    let colors = p
        .get("colors")
        .and_then(Value::as_table)
        .cloned()
        .unwrap_or_default();
    let nvim = match feature(p, "nvim") {
        Some(Value::String(s)) => s.clone(),
        _ => "generated".to_string(),
    };
    let data = Lua::dict([
        ("name", Lua::Str(name_of(p))),
        ("colorscheme", Lua::Str(nvim)),
        (
            "colors",
            Lua::Dict(
                colors
                    .iter()
                    .filter(|(_, x)| x.is_str())
                    .map(|(k, x)| (k.clone(), Lua::from_toml(x)))
                    .collect(),
            ),
        ),
        (
            "diff",
            p.get("diff")
                .map(Lua::from_toml)
                .unwrap_or(Lua::Dict(vec![])),
        ),
    ]);
    write(
        out.join("nvim.lua"),
        format!("-- gerado por `theme`\nreturn {}\n", data.render()),
    )
}

fn zsh(ctx: &Ctx, p: &Table, v: &Vars, out: &Path) -> anyhow::Result<()> {
    write(
        out.join("theme-active.zsh-theme"),
        template(ctx, "zsh-theme.tmpl", v)?,
    )?;
    let name = match feature(p, "zsh_theme") {
        Some(Value::String(s)) => s.clone(),
        _ => "theme-active".to_string(),
    };
    write(out.join("zsh_theme"), name)
}

fn neko(p: &Table, out: &Path) -> anyhow::Result<()> {
    let c = Keys::new(p, "colors");
    let m = Keys::new(p, "mascot");
    let rgb =
        |key: &str, default: &str| hex_rgb(&m.opt(key).unwrap_or_else(|| default.to_string()));
    let text = format!(
        "# gerado por `theme`\nNEKO_ENABLED={}\nNEKO_BODY='{}'\nNEKO_CAPTION='{}'\nNEKO_DIM='{}'\nNEKO_BG='{}'\nNEKO_BG_HEX='{}'\nNEKO_BORDER_HEX='{}'\n",
        if feature_on(p, "neko") { 1 } else { 0 },
        rgb("body", "#ff6ec7"),
        rgb("caption", "#05f2ff"),
        rgb("caption_dim", "#6b5fa8"),
        hex_rgb(&c.at("bg")),
        c.at("bg"),
        c.at("accent1"),
    );
    c.finish()?;
    write(out.join("neko.zsh"), text)
}

fn sgr(hex: &str, bold: bool) -> String {
    format!("{}38;2;{}", if bold { "1;" } else { "" }, hex_rgb(hex))
}

/// Python dict-literal semantics: a repeated key keeps its first position but takes the last value.
fn upsert(items: &mut Vec<(String, String)>, key: String, value: String) {
    match items.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = value,
        None => items.push((key, value)),
    }
}

fn env(p: &Table, out: &Path) -> anyhow::Result<()> {
    let mut lines =
        vec!["# gerado por `theme` — carregado pelo ~/.zshrc (exec zsh para aplicar)".to_string()];
    if !feature_on(p, "colorize") {
        lines.push("# tema sem colorização extra (visual original): nada a exportar".into());
        return write(out.join("env.zsh"), lines.join("\n") + "\n");
    }
    let c = Keys::new(p, "colors");
    let g = |k: &str| c.at(k);
    let bold_sgr = |k: &str| sgr(&g(k), true);
    let plain = |k: &str| sgr(&g(k), false);
    let ls: Vec<(&str, String)> = vec![
        ("rs", "0".into()),
        ("di", bold_sgr("blue")),
        ("ln", plain("accent2")),
        ("mh", "0".into()),
        ("pi", plain("yellow")),
        ("so", plain("magenta")),
        ("do", plain("magenta")),
        ("bd", bold_sgr("yellow")),
        ("cd", plain("yellow")),
        ("or", bold_sgr("red")),
        ("mi", plain("red")),
        (
            "su",
            format!("1;{};48;2;{}", plain("bg"), hex_rgb(&g("red"))),
        ),
        (
            "sg",
            format!("1;{};48;2;{}", plain("bg"), hex_rgb(&g("yellow"))),
        ),
        ("tw", bold_sgr("blue")),
        ("ow", bold_sgr("blue")),
        ("st", bold_sgr("blue")),
        ("ex", bold_sgr("green")),
    ];
    // keyed by color value: palettes that reuse one color for two roles collapse into one group
    let mut groups: Vec<(String, String)> = Vec::new();
    for (key, exts) in [
        (
            "accent1",
            "zip tar gz tgz xz bz2 7z rar zst deb rpm jar war",
        ),
        ("magenta", "png jpg jpeg gif svg webp bmp ico tiff avif"),
        ("accent2", "mp3 flac wav ogg m4a mp4 mkv mov avi webm"),
        (
            "yellow",
            "md txt pdf rst log csv json yaml yml toml ini conf env",
        ),
        (
            "green",
            "py js ts tsx jsx php rb go rs c h cpp java lua sh zsh vue css html sql",
        ),
    ] {
        upsert(&mut groups, g(key), exts.to_string());
    }
    let mut parts: Vec<String> = ls.iter().map(|(k, x)| format!("{k}={x}")).collect();
    for (col, exts) in &groups {
        parts.extend(
            exts.split_whitespace()
                .map(|e| format!("*.{e}={}", sgr(col, false))),
        );
    }
    let lscolors = parts.join(":");
    let eza = [
        format!("da={}", plain("dim")),
        format!("sn={}", plain("green")),
        format!("sb={}", plain("green")),
        format!("uu={}", plain("accent2")),
        format!("un={}", plain("accent2")),
        format!("gu={}", plain("magenta")),
        format!("gn={}", plain("magenta")),
        format!("ur={}", plain("yellow")),
        format!("uw={}", plain("accent1")),
        format!("ux={}", plain("green")),
        format!("ue={}", plain("green")),
        format!("gr={}", plain("yellow")),
        format!("gw={}", plain("accent1")),
        format!("gx={}", plain("green")),
        format!("tr={}", plain("yellow")),
        format!("tw={}", plain("accent1")),
        format!("tx={}", plain("green")),
        format!("hd=4;{}", plain("fg")),
        format!("lp={}", plain("accent2")),
        format!("cc={}", plain("accent1")),
        format!("gm={}", plain("blue")),
        format!("ga={}", plain("green")),
        format!("gd={}", plain("red")),
        format!("gv={}", plain("magenta")),
    ]
    .join(":");
    let fzf = format!(
        "--height=40% --layout=reverse --border=rounded --info=inline --color=bg:-1,bg+:{},fg:{},fg+:{},hl:{},hl+:{},info:{},prompt:{},pointer:{},marker:{},spinner:{},header:{},border:{},gutter:-1,query:{}",
        g("sel"),
        g("fg"),
        g("white"),
        g("accent1"),
        g("accent1"),
        g("accent2"),
        g("accent1"),
        g("accent1"),
        g("green"),
        g("accent2"),
        g("dim"),
        g("line"),
        g("white"),
    );
    let fg_of = |k: &str, extra: &str| format!("fg={}{extra}", g(k));
    let hs: Vec<(&str, String)> = vec![
        ("command", fg_of("accent2", "")),
        ("builtin", fg_of("accent2", ",bold")),
        ("alias", fg_of("accent2", "")),
        ("function", fg_of("accent2", "")),
        ("precommand", fg_of("accent1", ",italic")),
        ("reserved-word", fg_of("accent1", "")),
        ("arg0", fg_of("accent2", "")),
        ("path", fg_of("blue", ",underline")),
        ("unknown-token", fg_of("red", "")),
        ("single-hyphen-option", fg_of("magenta", "")),
        ("double-hyphen-option", fg_of("magenta", "")),
        ("comment", fg_of("dim", "")),
        ("single-quoted-argument", fg_of("green", "")),
        ("double-quoted-argument", fg_of("green", "")),
        ("dollar-double-quoted-argument", fg_of("yellow", "")),
        ("globbing", fg_of("yellow", "")),
        ("redirection", fg_of("accent1", "")),
        ("commandseparator", fg_of("accent1", "")),
        ("history-expansion", fg_of("yellow", "")),
        ("back-quoted-argument", fg_of("magenta", "")),
    ];
    lines.extend([
        format!("export LS_COLORS='{lscolors}'"),
        format!("export EZA_COLORS='{eza}'"),
        format!("export FZF_DEFAULT_OPTS=\"{fzf}\""),
        "export BAT_THEME=theme".into(),
        "export LG_CONFIG_FILE=\"$HOME/.config/lazygit/config.yml,$HOME/.config/theme/build/current/lazygit.yml\"".into(),
        "export RIPGREP_CONFIG_PATH=\"$HOME/.config/theme/build/current/ripgreprc\"".into(),
        "zstyle ':completion:*' list-colors ${(s.:.)LS_COLORS}".into(),
        format!("ZSH_AUTOSUGGEST_HIGHLIGHT_STYLE='fg={}'", g("dim")),
        "typeset -gA ZSH_HIGHLIGHT_STYLES".into(),
    ]);
    lines.extend(
        hs.iter()
            .map(|(k, x)| format!("ZSH_HIGHLIGHT_STYLES[{k}]='{x}'")),
    );
    lines.extend(
        [
            "if (( $+commands[eza] )); then",
            "  alias ls='eza --icons --group-directories-first'",
            "  alias ll='eza -l --icons --git --group-directories-first'",
            "  alias la='eza -la --icons --git --group-directories-first'",
            "  alias tree='eza --tree --icons'",
            "fi",
            "(( $+commands[bat] )) && alias bcat='bat --paging=never'",
        ]
        .map(String::from),
    );
    c.finish()?;
    write(out.join("env.zsh"), lines.join("\n") + "\n")
}

fn files(ctx: &Ctx, p: &Table, v: &Vars, out: &Path) -> anyhow::Result<()> {
    let colorize = feature_on(p, "colorize");
    let c = Keys::new(p, "colors");
    for (tmpl, name) in [
        ("btop.theme.tmpl", "btop.theme"),
        ("bat.tmTheme.tmpl", "bat.tmTheme"),
        ("lazygit.yml.tmpl", "lazygit.yml"),
        ("lazydocker.yml.tmpl", "lazydocker.yml"),
        ("modo.toml.tmpl", "modo.toml"),
        ("wtf.colors.yml.tmpl", "wtf.colors.yml"),
        ("spotatui.theme.yml.tmpl", "spotatui.theme.yml"),
    ] {
        let mut text = template(ctx, tmpl, v)?;
        if name == "spotatui.theme.yml" {
            // `|rgb` gives `r;g;b`; spotatui reads `r, g, b`
            text = text.replace(';', ", ");
        }
        write(
            out.join(name),
            if colorize {
                text
            } else {
                format!("# {name}: tema sem colorização extra\n")
            },
        )?;
    }
    let mut rg = "# ripgrep — gerado por `theme`\n".to_string();
    if colorize {
        let comma = |k: &str| hex_rgb(&c.at(k)).replace(';', ",");
        for (k, a, val) in [
            ("path", "fg", comma("accent2")),
            ("line", "fg", comma("dim")),
            ("column", "fg", comma("dim")),
            ("match", "fg", comma("accent1")),
            ("match", "style", "bold".to_string()),
        ] {
            rg.push_str(&format!("--colors={k}:{a}:{val}\n"));
        }
    }
    write(out.join("ripgreprc"), rg)?;

    let mut d = vec!["# delta — gerado por `theme`".to_string()];
    if colorize && which("delta").is_some() {
        let dd = Keys::new(p, "diff");
        let dget = |k: &str, default: &str| dd.opt(k).unwrap_or_else(|| default.to_string());
        let bg_alt = c.at("bg_alt");
        d.extend([
            "[core]".to_string(),
            "\tpager = delta".into(),
            "[interactive]".into(),
            "\tdiffFilter = delta --color-only".into(),
            "[merge]".into(),
            "\tconflictstyle = diff3".into(),
            "[delta]".into(),
            "\tnavigate = true".into(),
            "\tline-numbers = true".into(),
            "\tsyntax-theme = theme".into(),
            format!("\tplus-style = syntax \"{}\"", dget("add", &bg_alt)),
            format!("\tminus-style = syntax \"{}\"", dget("delete", &bg_alt)),
            format!(
                "\tplus-emph-style = syntax \"{}\"",
                dget("text", &c.at("sel"))
            ),
            format!(
                "\tminus-emph-style = syntax \"{}\" bold",
                dget("delete", &bg_alt)
            ),
            format!("\tfile-style = bold {}", c.at("accent2")),
            format!("\tfile-decoration-style = {} ul", c.at("accent1")),
            "\thunk-header-style = file line-number syntax".into(),
            format!("\thunk-header-decoration-style = {} box", c.at("accent1")),
            format!("\tline-numbers-minus-style = {}", c.at("red")),
            format!("\tline-numbers-plus-style = {}", c.at("green")),
            format!("\tline-numbers-zero-style = {}", c.at("dim")),
        ]);
    }
    c.finish()?;
    write(out.join("delta.gitconfig"), d.join("\n") + "\n")
}

fn claude(p: &Table, v: &Vars, out: &Path) -> anyhow::Result<()> {
    let c = Keys::new(p, "colors");
    let d = Keys::new(p, "diff");
    let g = |k: &str| c.at(k);
    let b = |i: usize| c.nth("brights", i);
    let add = d
        .opt("add")
        .unwrap_or_else(|| mix(&g("green"), &g("bg"), 0.8));
    let delete = d
        .opt("delete")
        .unwrap_or_else(|| mix(&g("red"), &g("bg"), 0.8));
    let add_dim = mix(&d.opt("add").unwrap_or_else(|| g("bg_alt")), &g("bg"), 0.5);
    let del_dim = mix(
        &d.opt("delete").unwrap_or_else(|| g("bg_alt")),
        &g("bg"),
        0.5,
    );
    let o: Vec<(&str, String)> = vec![
        ("claude", g("accent1")),
        ("claudeShimmer", b(1)),
        ("claudeBlue_FOR_SYSTEM_SPINNER", g("accent2")),
        ("claudeBlueShimmer_FOR_SYSTEM_SPINNER", b(6)),
        ("autoAccept", g("magenta")),
        ("autoAcceptShimmer", b(5)),
        ("skill", g("magenta")),
        ("bashBorder", g("accent1")),
        ("permission", g("accent2")),
        ("permissionShimmer", b(6)),
        ("planMode", g("green")),
        ("ide", g("blue")),
        ("promptBorder", g("dim")),
        ("promptBorderShimmer", g("subtle")),
        ("text", g("fg")),
        ("inverseText", g("bg")),
        ("inactive", g("dim")),
        ("inactiveShimmer", g("subtle")),
        ("subtle", g("subtle")),
        ("suggestion", g("accent2")),
        ("remember", g("blue")),
        ("background", g("accent2")),
        ("success", g("green")),
        ("error", g("red")),
        ("warning", g("yellow")),
        ("warningShimmer", mix(&g("yellow"), &g("white"), 0.35)),
        ("merged", g("magenta")),
        ("diffAdded", add),
        ("diffRemoved", delete),
        ("diffAddedDimmed", add_dim),
        ("diffRemovedDimmed", del_dim),
        ("diffAddedWord", mix(&g("green"), &g("bg"), 0.55)),
        ("diffRemovedWord", mix(&g("red"), &g("bg"), 0.55)),
        ("red_FOR_SUBAGENTS_ONLY", g("red")),
        ("blue_FOR_SUBAGENTS_ONLY", g("blue")),
        ("green_FOR_SUBAGENTS_ONLY", g("green")),
        ("yellow_FOR_SUBAGENTS_ONLY", g("yellow")),
        ("purple_FOR_SUBAGENTS_ONLY", g("magenta")),
        (
            "orange_FOR_SUBAGENTS_ONLY",
            mix(&g("yellow"), &g("red"), 0.5),
        ),
        ("pink_FOR_SUBAGENTS_ONLY", g("accent1")),
        ("cyan_FOR_SUBAGENTS_ONLY", g("cyan")),
        ("professionalBlue", g("blue")),
        ("chromeYellow", g("yellow")),
        ("clawd_body", g("accent1")),
        ("clawd_background", g("bg")),
        ("userMessageBackground", g("bg_alt")),
        (
            "userMessageBackgroundHover",
            mix(&g("bg_alt"), &g("white"), 0.06),
        ),
        ("composerSidebarBackground", g("bg_deep")),
        ("selectionBg", g("sel")),
        ("bashMessageBackgroundColor", g("bg_alt")),
        ("memoryBackgroundColor", g("bg_alt")),
        ("fastMode", g("accent2")),
        ("fastModeShimmer", b(6)),
        ("briefLabelYou", g("accent2")),
        ("briefLabelClaude", g("accent1")),
    ];
    c.finish()?;
    let overrides: serde_json::Map<String, serde_json::Value> = o
        .into_iter()
        .map(|(k, x)| (k.to_string(), serde_json::Value::String(x)))
        .collect();
    let mut data = serde_json::Map::new();
    data.insert(
        "name".into(),
        serde_json::Value::String(
            v.get("label")
                .map(crate::template::py_str)
                .unwrap_or_default(),
        ),
    );
    data.insert("base".into(), "dark".into());
    data.insert("overrides".into(), serde_json::Value::Object(overrides));
    write(
        out.join("claude-theme.json"),
        serde_json::to_string_pretty(&serde_json::Value::Object(data))? + "\n",
    )
}

/// One TextMate rule of `editor.tokenColorCustomizations`.
fn token_rule(scopes: &[&str], fg: String, style: Option<&str>) -> serde_json::Value {
    let mut settings = serde_json::Map::new();
    settings.insert("foreground".into(), fg.into());
    if let Some(s) = style {
        settings.insert("fontStyle".into(), s.into());
    }
    serde_json::json!({ "scope": scopes, "settings": settings })
}

/// VS Code: the keys `install` merges into the user's settings.json, mirroring nvim's colorscheme
/// (`nvim/colors/theme.lua`): same roles for syntax, same bars/popups/tree colors. The terminal inside
/// VS Code gets the same ANSI palette as WezTerm.
fn vscode(p: &Table, out: &Path) -> anyhow::Result<()> {
    if !feature_on(p, "colorize") {
        return write(out.join("vscode.json"), "{}\n");
    }
    let c = Keys::new(p, "colors");
    let d = Keys::new(p, "diff");
    let g = |k: &str| c.at(k);
    let light = p.get("kind").and_then(Value::as_str) == Some("light");
    let mut ui: Vec<(String, String)> = vec![
        // base
        ("foreground", g("fg")),
        ("descriptionForeground", g("subtle")),
        ("disabledForeground", g("dim")),
        ("focusBorder", g("accent1")),
        ("selection.background", g("sel")),
        ("icon.foreground", g("subtle")),
        ("textLink.foreground", g("accent2")),
        ("textLink.activeForeground", g("accent1")),
        ("textCodeBlock.background", g("bg_alt")),
        ("widget.shadow", g("bg_deep")),
        ("errorForeground", g("red")),
        // editor
        ("editor.background", g("bg")),
        ("editor.foreground", g("fg")),
        ("editorLineNumber.foreground", g("dim")),
        ("editorLineNumber.activeForeground", g("accent1")),
        ("editor.lineHighlightBackground", g("bg_alt")),
        ("editor.lineHighlightBorder", g("bg_alt")),
        ("editor.selectionBackground", g("sel")),
        ("editor.inactiveSelectionBackground", g("line")),
        ("editor.selectionHighlightBackground", g("line")),
        ("editor.wordHighlightBackground", g("line")),
        ("editor.findMatchBackground", g("accent1")),
        ("editor.findMatchHighlightBackground", g("sel")),
        ("editorCursor.foreground", g("accent1")),
        ("editorBracketMatch.background", g("line")),
        ("editorBracketMatch.border", g("accent2")),
        ("editorWhitespace.foreground", g("line")),
        ("editorIndentGuide.background1", g("line")),
        ("editorIndentGuide.activeBackground1", g("dim")),
        ("editorRuler.foreground", g("line")),
        ("editorGutter.background", g("bg")),
        ("editorGutter.addedBackground", g("green")),
        ("editorGutter.modifiedBackground", g("blue")),
        ("editorGutter.deletedBackground", g("red")),
        ("editorError.foreground", g("red")),
        ("editorWarning.foreground", g("yellow")),
        ("editorInfo.foreground", g("accent2")),
        ("editorHint.foreground", g("blue")),
        (
            "diffEditor.insertedLineBackground",
            d.opt("add").unwrap_or_else(|| g("bg_alt")),
        ),
        (
            "diffEditor.removedLineBackground",
            d.opt("delete").unwrap_or_else(|| g("bg_alt")),
        ),
        (
            "diffEditor.insertedTextBackground",
            d.opt("text").unwrap_or_else(|| g("sel")),
        ),
        (
            "diffEditor.removedTextBackground",
            d.opt("text").unwrap_or_else(|| g("sel")),
        ),
        // widgets (autocomplete, hover, find): borders and highlight like nvim's Pmenu / FloatBorder
        ("editorWidget.background", g("bg_alt")),
        ("editorWidget.border", g("accent1")),
        ("editorSuggestWidget.background", g("bg_alt")),
        ("editorSuggestWidget.border", g("accent1")),
        ("editorSuggestWidget.selectedBackground", g("sel")),
        ("editorSuggestWidget.highlightForeground", g("accent2")),
        ("editorHoverWidget.background", g("bg_alt")),
        ("editorHoverWidget.border", g("accent1")),
        ("peekViewEditor.background", g("bg_alt")),
        ("peekViewResult.background", g("bg_deep")),
        ("peekViewTitle.background", g("bg_deep")),
        ("peekViewTitleLabel.foreground", g("accent2")),
        ("peekView.border", g("accent1")),
        // bars: nvim's tabline/statusline use bg_deep, the active tab bg + accent2
        ("titleBar.activeBackground", g("bg_deep")),
        ("titleBar.inactiveBackground", g("bg_deep")),
        ("titleBar.activeForeground", g("fg")),
        ("titleBar.inactiveForeground", g("dim")),
        ("activityBar.background", g("bg_deep")),
        ("activityBar.foreground", g("accent2")),
        ("activityBar.inactiveForeground", g("dim")),
        ("activityBar.activeBorder", g("accent1")),
        ("activityBarBadge.background", g("accent1")),
        ("activityBarBadge.foreground", g("bg")),
        ("sideBar.background", g("bg")),
        ("sideBar.foreground", g("fg")),
        ("sideBar.border", g("line")),
        ("sideBarTitle.foreground", g("accent1")),
        ("sideBarSectionHeader.background", g("bg_deep")),
        ("sideBarSectionHeader.foreground", g("accent2")),
        ("statusBar.background", g("bg_deep")),
        ("statusBar.foreground", g("fg")),
        ("statusBar.border", g("line")),
        ("statusBar.noFolderBackground", g("bg_deep")),
        ("statusBar.debuggingBackground", g("accent1")),
        ("statusBar.debuggingForeground", g("bg")),
        ("statusBarItem.hoverBackground", g("sel")),
        ("statusBarItem.remoteBackground", g("accent1")),
        ("statusBarItem.remoteForeground", g("bg")),
        ("tab.activeBackground", g("bg")),
        ("tab.activeForeground", g("accent2")),
        ("tab.activeBorderTop", g("accent1")),
        ("tab.inactiveBackground", g("bg_deep")),
        ("tab.inactiveForeground", g("dim")),
        ("tab.border", g("bg_deep")),
        ("tab.hoverBackground", g("bg_alt")),
        ("tab.unfocusedActiveForeground", g("subtle")),
        ("editorGroupHeader.tabsBackground", g("bg_deep")),
        ("editorGroup.border", g("line")),
        ("breadcrumb.foreground", g("dim")),
        ("breadcrumb.focusForeground", g("accent2")),
        ("breadcrumb.activeSelectionForeground", g("accent1")),
        ("panel.background", g("bg")),
        ("panel.border", g("line")),
        ("panelTitle.activeForeground", g("accent2")),
        ("panelTitle.activeBorder", g("accent1")),
        ("panelTitle.inactiveForeground", g("dim")),
        // lists and trees (the explorer plays neo-tree's part)
        ("list.activeSelectionBackground", g("sel")),
        ("list.activeSelectionForeground", g("accent2")),
        ("list.inactiveSelectionBackground", g("line")),
        ("list.inactiveSelectionForeground", g("fg")),
        ("list.hoverBackground", g("bg_alt")),
        ("list.focusBackground", g("sel")),
        ("list.highlightForeground", g("accent2")),
        ("tree.indentGuidesStroke", g("line")),
        // controls
        ("button.background", g("accent1")),
        ("button.foreground", g("bg")),
        ("button.hoverBackground", g("accent2")),
        ("input.background", g("bg_alt")),
        ("input.border", g("line")),
        ("input.foreground", g("fg")),
        ("input.placeholderForeground", g("dim")),
        ("inputOption.activeBorder", g("accent1")),
        ("dropdown.background", g("bg_alt")),
        ("dropdown.border", g("line")),
        ("badge.background", g("accent1")),
        ("badge.foreground", g("bg")),
        ("scrollbar.shadow", g("bg_deep")),
        ("scrollbarSlider.background", format!("{}99", g("line"))),
        ("scrollbarSlider.hoverBackground", g("sel")),
        ("scrollbarSlider.activeBackground", g("dim")),
        ("progressBar.background", g("accent1")),
        ("menu.background", g("bg_alt")),
        ("menu.selectionBackground", g("sel")),
        ("menu.selectionForeground", g("accent2")),
        ("quickInput.background", g("bg_alt")),
        ("quickInputList.focusBackground", g("sel")),
        ("pickerGroup.foreground", g("accent2")),
        ("pickerGroup.border", g("line")),
        ("notifications.background", g("bg_alt")),
        ("notificationCenterHeader.background", g("bg_deep")),
        // git decorations (neo-tree's git colors)
        ("gitDecoration.modifiedResourceForeground", g("blue")),
        ("gitDecoration.addedResourceForeground", g("green")),
        ("gitDecoration.untrackedResourceForeground", g("yellow")),
        ("gitDecoration.deletedResourceForeground", g("red")),
        ("gitDecoration.conflictingResourceForeground", g("red")),
        ("gitDecoration.ignoredResourceForeground", g("dim")),
        // integrated terminal: the same ANSI palette as WezTerm
        ("terminal.background", g("bg")),
        ("terminal.foreground", g("fg")),
        ("terminal.selectionBackground", g("sel")),
        ("terminalCursor.foreground", g("accent1")),
        ("terminal.border", g("line")),
    ]
    .into_iter()
    .map(|(k, x)| (k.to_string(), x))
    .collect();
    for (i, n) in [
        "Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White",
    ]
    .into_iter()
    .enumerate()
    {
        ui.push((format!("terminal.ansi{n}"), c.nth("ansi", i)));
        ui.push((format!("terminal.ansiBright{n}"), c.nth("brights", i)));
    }
    // unused code is drawn at this alpha; the default (~63%) pushes already-soft text into the background on light themes
    if light {
        ui.push((
            "editorUnnecessaryCode.opacity".to_string(),
            "#000000c8".to_string(),
        ));
    }

    // same split of roles as nvim: Keyword/Statement=accent1, Function=accent2, String=green, Constant/Number=yellow,
    // Type=blue, Operator/PreProc=magenta, Comment=dim, Delimiter=delim
    let rules = vec![
        token_rule(
            &["comment", "punctuation.definition.comment"],
            g("dim"),
            Some("italic"),
        ),
        token_rule(
            &["string", "string.quoted", "punctuation.definition.string"],
            g("green"),
            None,
        ),
        token_rule(
            &[
                "constant.numeric",
                "constant.character",
                "constant.other",
                "variable.other.constant",
            ],
            g("yellow"),
            None,
        ),
        token_rule(
            &["constant.language", "constant.language.boolean"],
            g("yellow"),
            Some("bold"),
        ),
        token_rule(
            &[
                "keyword",
                "keyword.control",
                "storage",
                "storage.type",
                "storage.modifier",
            ],
            g("accent1"),
            Some("italic"),
        ),
        token_rule(
            &[
                "keyword.operator",
                "keyword.operator.assignment",
                "keyword.operator.arithmetic",
            ],
            g("magenta"),
            None,
        ),
        token_rule(
            &[
                "keyword.control.import",
                "keyword.control.from",
                "keyword.control.export",
                "meta.preprocessor",
                "keyword.other.use",
                "support.other.namespace",
            ],
            g("magenta"),
            None,
        ),
        token_rule(
            &[
                "entity.name.function",
                "support.function",
                "meta.function-call",
                "entity.name.function.member",
            ],
            g("accent2"),
            None,
        ),
        token_rule(
            &[
                "entity.name.type",
                "entity.name.class",
                "entity.other.inherited-class",
                "support.type",
                "support.class",
                "entity.name.namespace",
                "storage.type.class",
            ],
            g("blue"),
            None,
        ),
        token_rule(
            &[
                "variable",
                "variable.other",
                "variable.parameter",
                "meta.definition.variable",
            ],
            g("fg"),
            None,
        ),
        token_rule(
            &[
                "variable.language",
                "variable.language.this",
                "variable.language.self",
            ],
            g("accent1"),
            Some("italic"),
        ),
        token_rule(
            &["punctuation", "meta.brace", "meta.delimiter"],
            g("delim"),
            None,
        ),
        token_rule(
            &["entity.name.tag", "punctuation.definition.tag"],
            g("accent1"),
            None,
        ),
        token_rule(
            &["entity.other.attribute-name"],
            g("accent2"),
            Some("italic"),
        ),
        token_rule(
            &[
                "support.type.property-name",
                "meta.object-literal.key",
                "variable.object.property",
            ],
            g("accent2"),
            None,
        ),
        token_rule(
            &["markup.heading", "entity.name.section"],
            g("accent1"),
            Some("bold"),
        ),
        token_rule(&["markup.bold"], g("fg"), Some("bold")),
        token_rule(&["markup.italic"], g("fg"), Some("italic")),
        token_rule(
            &["markup.inline.raw", "markup.fenced_code"],
            g("green"),
            None,
        ),
        token_rule(
            &["markup.underline.link", "string.other.link"],
            g("accent2"),
            None,
        ),
        token_rule(&["markup.inserted"], g("green"), None),
        token_rule(&["markup.deleted"], g("red"), None),
        token_rule(&["markup.changed"], g("blue"), None),
        token_rule(&["invalid", "invalid.illegal"], g("red"), None),
    ];
    let semantic: serde_json::Map<String, serde_json::Value> = [
        ("function", "accent2"),
        ("method", "accent2"),
        ("class", "blue"),
        ("interface", "blue"),
        ("type", "blue"),
        ("enum", "blue"),
        ("namespace", "magenta"),
        ("variable", "fg"),
        ("parameter", "fg"),
        ("property", "fg"),
        ("enumMember", "yellow"),
        ("keyword", "accent1"),
        ("comment", "dim"),
    ]
    .into_iter()
    .map(|(k, role)| (k.to_string(), g(role).into()))
    .collect();
    c.finish()?;

    let colors: serde_json::Map<String, serde_json::Value> =
        ui.into_iter().map(|(k, x)| (k, x.into())).collect();
    let mut data = serde_json::json!({
        "workbench.colorCustomizations": colors,
        "editor.tokenColorCustomizations": { "textMateRules": rules },
        "editor.semanticTokenColorCustomizations": { "enabled": true, "rules": semantic },
    });
    // what the palette does not cover falls back to the base theme, which must match the palette's brightness
    if light {
        data["workbench.colorTheme"] = "Default Light Modern".into();
    }
    write(
        out.join("vscode.json"),
        serde_json::to_string_pretty(&data)? + "\n",
    )
}

/// 256-color cube / gray ramp -> RGB, as xterm defines it.
fn xterm(n: u32) -> (u32, u32, u32) {
    if n < 232 {
        let n = n - 16;
        let level = |x: u32| if x == 0 { 0 } else { 55 + 40 * x };
        (level(n / 36), level(n / 6 % 6), level(n % 6))
    } else {
        let g = 8 + 10 * (n - 232);
        (g, g, g)
    }
}

/// Which of the terminal's 16 ANSI colors stands closest (by hue) to xterm color `n`.
fn pick(n: u32) -> &'static str {
    let (r, g, b) = xterm(n);
    let (h, s, val) = rgb_to_hsv(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    if s < 0.2 {
        return if val > 0.55 { "35" } else { "90" }; // cloud = accent1 (ANSI 5)
    }
    let h = h * 360.0;
    if !(15.0..340.0).contains(&h) {
        "31"
    } else if h < 45.0 {
        "91"
    } else if h < 70.0 {
        "33"
    } else if h < 170.0 {
        "32"
    } else if h < 240.0 {
        "36" // rain/snow = accent2 (ANSI 6)
    } else if h < 260.0 {
        "34"
    } else {
        "35"
    }
}

fn wttr(p: &Table, out: &Path) -> anyhow::Result<()> {
    let mut lines = vec![
        "# wttr.in — gerado por `theme`; remapeia cores 256 para a paleta ANSI do terminal"
            .to_string(),
    ];
    if feature_on(p, "colorize") {
        for n in 16..256u32 {
            lines.push(format!("s/\\x1b\\[38;5;{n}m/\\x1b[{}m/g", pick(n)));
        }
        lines.push("1s/.*/\\x1b[1;35m&\\x1b[0m/".into());
    }
    write(out.join("wttr.sed"), lines.join("\n") + "\n")
}

pub fn label_of(p: &Table) -> String {
    label(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wttr_picks_follow_hue_buckets() {
        assert_eq!(pick(196), "31"); // pure red
        assert_eq!(pick(46), "32"); // pure green
        assert_eq!(pick(21), "34"); // pure blue
        assert_eq!(pick(250), "35"); // light gray = cloud
        assert_eq!(pick(240), "90"); // dark gray
    }

    #[test]
    fn color_groups_collapse_like_a_python_dict() {
        let mut g = Vec::new();
        upsert(&mut g, "#aaa".into(), "first".into());
        upsert(&mut g, "#bbb".into(), "second".into());
        upsert(&mut g, "#aaa".into(), "third".into());
        assert_eq!(
            g,
            [
                ("#aaa".to_string(), "third".to_string()),
                ("#bbb".to_string(), "second".to_string())
            ]
        );
    }
}
