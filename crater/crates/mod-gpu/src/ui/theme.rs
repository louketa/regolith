use ratatui::style::{Color, Modifier, Style};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct Theme {
    pub accent: Color,
    pub accent2: Color,
    pub ok: Color,
    pub warn: Color,
    pub bad: Color,
    pub text: Color,
    pub muted: Color,
    pub selected_bg: Color,
}

impl Theme {
    /// Modo GPU: sóbrio (verde/âmbar/vermelho), como o painel original.
    pub const GPU: Theme = Theme {
        accent: Color::Rgb(61, 214, 140),
        accent2: Color::Rgb(96, 165, 250),
        ok: Color::Rgb(61, 214, 140),
        warn: Color::Rgb(245, 165, 36),
        bad: Color::Rgb(240, 80, 110),
        text: Color::Rgb(231, 234, 240),
        muted: Color::Rgb(130, 138, 152),
        selected_bg: Color::Rgb(44, 49, 61),
    };

    /// Modo QWEN: neon ciano/magenta sobre roxo, como o painel original.
    pub const QWEN: Theme = Theme {
        accent: Color::Rgb(0, 240, 255),
        accent2: Color::Rgb(255, 42, 160),
        ok: Color::Rgb(57, 255, 176),
        warn: Color::Rgb(255, 196, 0),
        bad: Color::Rgb(255, 54, 110),
        text: Color::Rgb(224, 240, 255),
        muted: Color::Rgb(124, 112, 168),
        selected_bg: Color::Rgb(50, 36, 90),
    };

    pub fn text(&self) -> Style {
        Style::default().fg(self.text)
    }
    pub fn muted(&self) -> Style {
        Style::default().fg(self.muted)
    }
    pub fn bold(&self, c: Color) -> Style {
        Style::default().fg(c).add_modifier(Modifier::BOLD)
    }
    pub fn selected(&self) -> Style {
        Style::default()
            .bg(self.selected_bg)
            .add_modifier(Modifier::BOLD)
    }
}

/// Cores vindas do motor de temas (`theme`): `build/current/modo.toml`, gerado a partir da paleta ativa.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineTheme {
    pub name: String,
    accent1: Color,
    accent2: Color,
    ok: Color,
    warn: Color,
    bad: Color,
    text: Color,
    muted: Color,
    selected: Color,
}

impl EngineTheme {
    /// GPU usa accent1 como destaque; QWEN inverte (accent2 primeiro) para as abas continuarem distintas.
    pub fn for_tab(&self, qwen: bool) -> Theme {
        let (accent, accent2) = if qwen {
            (self.accent2, self.accent1)
        } else {
            (self.accent1, self.accent2)
        };
        Theme {
            accent,
            accent2,
            ok: self.ok,
            warn: self.warn,
            bad: self.bad,
            text: self.text,
            muted: self.muted,
            selected_bg: self.selected,
        }
    }
}

fn parse_hex(v: &str) -> Option<Color> {
    let h = v.trim().trim_matches('"').strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Lê `chave = "valor"` linha a linha. Sem todas as chaves (ex.: tema `classic`) devolve None -> tema embutido.
pub fn parse_engine(text: &str) -> Option<EngineTheme> {
    let mut name = None;
    let mut c: std::collections::HashMap<&str, Color> = Default::default();
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        if k == "name" {
            name = Some(v.trim_matches('"').to_string());
        } else if let Some(col) = parse_hex(v.split(" #").next().unwrap_or(v)) {
            c.insert(k, col);
        }
    }
    Some(EngineTheme {
        name: name?,
        accent1: *c.get("accent1")?,
        accent2: *c.get("accent2")?,
        ok: *c.get("ok")?,
        warn: *c.get("warn")?,
        bad: *c.get("bad")?,
        text: *c.get("text")?,
        muted: *c.get("muted")?,
        selected: *c.get("selected")?,
    })
}

/// `~/.config/theme/build` (onde o motor grava `current/` e o marcador `.active`).
pub fn engine_build_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/theme/build"))
}

/// Conteúdo do marcador `.active` (o motor o grava por último, quando tudo está pronto).
pub fn read_marker(build: &Path) -> Option<String> {
    std::fs::read_to_string(build.join(".active"))
        .ok()
        .map(|s| s.trim().to_string())
}

pub fn load_engine(build: &Path) -> Option<EngineTheme> {
    parse_engine(&std::fs::read_to_string(build.join("current/modo.toml")).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = "# crater - tema gerado\nname     = \"cyberpunk\"\naccent1  = \"#ff2a6d\"\naccent2  = \"#05f2ff\"\nok = \"#00ffa3\"\nwarn = \"#fcee0a\"\nbad = \"#ff2a6d\"\ntext = \"#d3dcea\"\nmuted = \"#5c6b80\"\nline = \"#1f2a37\"\nselected = \"#12404a\"\n";

    #[test]
    fn parses_generated_file() {
        let t = parse_engine(TOML).unwrap();
        assert_eq!(t.name, "cyberpunk");
        assert_eq!(t.for_tab(false).accent, Color::Rgb(0xff, 0x2a, 0x6d));
        assert_eq!(t.for_tab(true).accent, Color::Rgb(0x05, 0xf2, 0xff));
        assert_eq!(t.for_tab(false).selected_bg, Color::Rgb(0x12, 0x40, 0x4a));
    }

    #[test]
    fn classic_or_broken_file_falls_back() {
        assert!(parse_engine("# modo.toml: tema sem colorização extra\n").is_none());
        assert!(parse_engine("name = \"x\"\naccent1 = \"#zzzzzz\"\n").is_none());
        assert!(parse_engine("").is_none());
    }
}
