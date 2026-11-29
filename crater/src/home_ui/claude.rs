//! The cards of the Claude Code dashboard (`kind = "claude"` panels). Each card is a function from the session data
//! to lines (testable); the portrait and the activity chart are the only parts painted cell by cell.
//!
//! Several sessions can run at once (work and personal accounts, several panes): the Agent and Context cards show all
//! of them, the other cards describe the one picked with `h`/`l` (`HomeTab::claude_sel`, else the latest active).

use crate::home_cfg::ClaudeView;
use crate::home_src::claude::{self, AgentState, BUCKETS, Claude, Phase, PhaseInfo, Step};
use crate::home_src::local;
use crate::ui::spinner;
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::sync::OnceLock;

mod room;
mod room3d;
pub(crate) use room::{is_3d, toggle_iso};
pub(crate) use room3d::{animating, focus_off, focus_on, focused, hit};

/// Agent Smith animations, one file per state: first line `W H N`, then N frames of H lines of W RGB pixels
/// (`rrggbb`). Two pixel rows become one text row (upper half block: foreground = upper pixel, background = lower).
const ANIM_IDLE: &str = include_str!("../../assets/agent_idle.hex");
const ANIM_WORKING: &str = include_str!("../../assets/agent_working.hex");
const ANIM_ATTENTION: &str = include_str!("../../assets/agent_attention.hex");
const ANIM_COMPLETED: &str = include_str!("../../assets/agent_completed.hex");

struct Anim {
    w: usize,
    h: usize,
    frames: Vec<Vec<[u8; 3]>>,
}

fn anim_source(state: AgentState) -> &'static str {
    match state {
        AgentState::Idle => ANIM_IDLE,
        AgentState::Working => ANIM_WORKING,
        AgentState::Attention => ANIM_ATTENTION,
        AgentState::Completed => ANIM_COMPLETED,
    }
}

/// The animation of `state`, decoded once: the cards ask for it on every redraw.
fn load_anim(state: AgentState) -> Option<&'static Anim> {
    static ANIMS: OnceLock<[Option<Anim>; 4]> = OnceLock::new();
    let all = ANIMS.get_or_init(|| {
        [
            AgentState::Idle,
            AgentState::Working,
            AgentState::Attention,
            AgentState::Completed,
        ]
        .map(|s| parse_anim(anim_source(s)))
    });
    all[match state {
        AgentState::Idle => 0,
        AgentState::Working => 1,
        AgentState::Attention => 2,
        AgentState::Completed => 3,
    }]
    .as_ref()
}

fn parse_anim(src: &str) -> Option<Anim> {
    let mut it = src.lines();
    let head: Vec<usize> = it
        .next()?
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    let (&w, &h, &n) = (head.first()?, head.get(1)?, head.get(2)?);
    let mut frames = Vec::with_capacity(n);
    for _ in 0..n {
        let mut rgb = Vec::with_capacity(w * h);
        for l in it.by_ref().take(h) {
            for x in 0..w {
                let v = u32::from_str_radix(l.get(x * 6..x * 6 + 6).unwrap_or("000000"), 16)
                    .unwrap_or(0);
                rgb.push([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
            }
        }
        if rgb.len() == w * h {
            frames.push(rgb);
        }
    }
    (!frames.is_empty()).then_some(Anim { w, h, frames })
}

/// How long each frame stays on screen (the pace of the original GIFs).
fn frame_ms(state: AgentState) -> u64 {
    match state {
        AgentState::Working => 180,
        AgentState::Completed | AgentState::Attention => 350,
        AgentState::Idle => 650,
    }
}

/// Which frame of an `n`-frame loop shows at `ms` since the epoch.
pub(super) fn frame_index(state: AgentState, ms: u64, n: usize) -> usize {
    (ms / frame_ms(state)) as usize % n.max(1)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Text rows a portrait `cols` wide needs to keep the picture's proportions.
fn portrait_rows(cols: usize) -> usize {
    let Some(a) = load_anim(AgentState::Idle) else {
        return 0;
    };
    (cols * a.h).div_ceil(a.w).div_ceil(2).max(1)
}

/// Quadrant glyphs indexed by mask (bit 0 upper-left, 1 upper-right, 2 lower-left, 3 lower-right).
const QUADRANTS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];

/// The glyph of a sextant mask (2 sub-pixels wide, 3 tall; bit `i` is sub-pixel `i` in reading order). Unicode
/// leaves the empty cell, the full cell and the two halves out of the sextant block (they already exist as space,
/// `█`, `▌` and `▐`), so the code points skip those four masks.
fn sextant_glyph(mask: usize) -> char {
    match mask {
        0 => ' ',
        63 => '█',
        21 => '▌',
        42 => '▐',
        m => char::from_u32(0x1FB00 + (m - 1 - usize::from(m > 21) - usize::from(m > 42)) as u32)
            .unwrap_or('█'),
    }
}

/// The split of a cell's sub-pixels into two colours that paints it best: the mask (bit `i` set = sub-pixel `i` takes the
/// foreground), the foreground and the background. Each side is the mean colour of its pixels and the split with the
/// least squared error wins.
fn best_split(p: &[[u8; 3]]) -> (usize, [u8; 3], [u8; 3]) {
    let mean = |mask: usize, set: bool| -> ([u8; 3], u32) {
        let (mut sum, mut n) = ([0u32; 3], 0u32);
        for (i, px) in p.iter().enumerate() {
            if ((mask >> i) & 1 == 1) == set {
                for (s, c) in sum.iter_mut().zip(px) {
                    *s += u32::from(*c);
                }
                n += 1;
            }
        }
        let n1 = n.max(1);
        (
            [
                (sum[0] / n1) as u8,
                (sum[1] / n1) as u8,
                (sum[2] / n1) as u8,
            ],
            n,
        )
    };
    let err = |mask: usize, fg: [u8; 3], bg: [u8; 3]| -> u32 {
        p.iter()
            .enumerate()
            .map(|(i, px)| {
                let m = if (mask >> i) & 1 == 1 { fg } else { bg };
                px.iter()
                    .zip(m)
                    .map(|(a, b)| u32::from(*a).abs_diff(u32::from(b)).pow(2))
                    .sum::<u32>()
            })
            .sum()
    };
    let mut best = (u32::MAX, 0usize, [0u8; 3], [0u8; 3]);
    for mask in 0..1usize << p.len() {
        let (fg, nf) = mean(mask, true);
        let (bg, nb) = mean(mask, false);
        let (fg, bg) = (if nf == 0 { bg } else { fg }, if nb == 0 { fg } else { bg });
        let e = err(mask, fg, bg);
        if e < best.0 {
            best = (e, mask, fg, bg);
        }
    }
    (best.1, best.2, best.3)
}

/// The glyph, foreground and background that best paint a cell from its 2x2 sub-pixels (the fallback look).
fn quadrant_cell(p: [[u8; 3]; 4]) -> (char, [u8; 3], [u8; 3]) {
    let (mask, fg, bg) = best_split(&p);
    (QUADRANTS[mask], fg, bg)
}

/// The same from 2x3 sub-pixels: 50% more vertical detail in the same cell, which is what keeps a small portrait readable.
fn sextant_cell(p: [[u8; 3]; 6]) -> (char, [u8; 3], [u8; 3]) {
    let (mask, fg, bg) = best_split(&p);
    (sextant_glyph(mask), fg, bg)
}

/// Whether the portrait is drawn with sextants (default) or with the quadrants of before: `HUB_SMITH_GLYPHS=quadrant`
/// is the way out for a font or terminal that lacks the sextant block (U+1FB00..1FB3B).
fn use_sextants() -> bool {
    static SEXTANTS: OnceLock<bool> = OnceLock::new();
    *SEXTANTS.get_or_init(|| {
        !std::env::var("HUB_SMITH_GLYPHS").is_ok_and(|v| v.trim().eq_ignore_ascii_case("quadrant"))
    })
}

/// Sharpening applied to the shrunk picture: a box average smooths everything, so the face melts into a patch at 12
/// columns. An unsharp mask (3x3 gaussian) plus a little contrast brings eyes, glasses and tie back.
const SHARPEN_AMOUNT: f32 = 1.0;
const CONTRAST_GAIN: f32 = 1.10;
const CONTRAST_PIVOT: f32 = 96.0;

fn sharpen(grid: &[[u8; 3]], w: usize, h: usize) -> Vec<[u8; 3]> {
    const K: [[f32; 3]; 3] = [[1.0, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0]];
    let at = |x: isize, y: isize| {
        grid[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize]
    };
    let mut out = Vec::with_capacity(grid.len());
    for y in 0..h as isize {
        for x in 0..w as isize {
            let c = at(x, y);
            let mut px = [0u8; 3];
            for (ch, o) in px.iter_mut().enumerate() {
                let mut blur = 0.0;
                for (dy, row) in K.iter().enumerate() {
                    for (dx, k) in row.iter().enumerate() {
                        blur += k * f32::from(at(x + dx as isize - 1, y + dy as isize - 1)[ch]);
                    }
                }
                let v = f32::from(c[ch]) + SHARPEN_AMOUNT * (f32::from(c[ch]) - blur / 16.0);
                *o = (CONTRAST_PIVOT + (v - CONTRAST_PIVOT) * CONTRAST_GAIN)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            out.push(px);
        }
    }
    out
}

fn rgb_to_hsv(c: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let (c, h6) = (v * s, h.rem_euclid(360.0) / 60.0);
    let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m].map(|n| (n * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// The hue (degrees) the Matrix rain should take: the theme's accent. A grey or dark accent has no hue worth taking
/// and, like a colour that is not truecolor, leaves the art as drawn.
pub(crate) fn accent_hue(th: &Theme) -> Option<f32> {
    let Color::Rgb(r, g, b) = th.accent else {
        return None;
    };
    let (h, s, v) = rgb_to_hsv([r, g, b]);
    (s >= 0.2 && v >= 0.3).then_some(h)
}

/// How much of a pixel belongs to the green rain: full for green, fading out toward yellow and cyan, and none for
/// the greys, the skin and the shirt, which have no (or another) hue.
fn rain_weight(h: f32, s: f32) -> f32 {
    let dh = (h - 125.0).abs();
    let hue = if dh <= 35.0 {
        1.0
    } else {
        (1.0 - (dh - 35.0) / 25.0).max(0.0)
    };
    hue * ((s - 0.15) / 0.25).clamp(0.0, 1.0)
}

/// Moves only the green of the art (the rain behind Smith, and its glow on the suit) to `hue`, keeping each pixel's
/// brightness and saturation; everything else stays as drawn.
fn recolor_rain(px: [u8; 3], hue: f32) -> [u8; 3] {
    let (h, s, v) = rgb_to_hsv(px);
    let w = rain_weight(h, s);
    if w == 0.0 {
        return px;
    }
    let to = hsv_to_rgb(hue, s, v);
    let mut out = px;
    for i in 0..3 {
        out[i] = (f32::from(px[i]) + (f32::from(to[i]) - f32::from(px[i])) * w).round() as u8;
    }
    out
}

/// One frame of the state's animation scaled (box average) to `cols` x `rows` text cells, 2x3 samples per cell
/// (2x2 with the quadrant fallback); `rain` is the hue the green background takes (`accent_hue`), `None` = as drawn.
pub(crate) fn portrait_lines(
    state: AgentState,
    frame: usize,
    cols: usize,
    rows: usize,
    rain: Option<f32>,
) -> Vec<Line<'static>> {
    portrait_cells(state, frame, cols, rows, use_sextants(), rain)
}

fn portrait_cells(
    state: AgentState,
    frame: usize,
    cols: usize,
    rows: usize,
    sextants: bool,
    rain: Option<f32>,
) -> Vec<Line<'static>> {
    let Some(a) = load_anim(state) else {
        return Vec::new();
    };
    let src = &a.frames[frame % a.frames.len()];
    let recolored: Vec<[u8; 3]>;
    let px: &Vec<[u8; 3]> = match rain {
        Some(hue) => {
            recolored = src.iter().map(|p| recolor_rain(*p, hue)).collect();
            &recolored
        }
        None => src,
    };
    let (cols, rows) = (cols.max(1), rows.max(1));
    let ky = if sextants { 3 } else { 2 };
    let (tw, th) = (cols * 2, rows * ky);
    let sample = |tx: usize, ty: usize| -> [u8; 3] {
        let (x0, x1) = (
            tx * a.w / tw,
            ((tx + 1) * a.w / tw).max(tx * a.w / tw + 1).min(a.w),
        );
        let (y0, y1) = (
            ty * a.h / th,
            ((ty + 1) * a.h / th).max(ty * a.h / th + 1).min(a.h),
        );
        let (mut sum, mut n) = ([0u32; 3], 0u32);
        for y in y0..y1 {
            for x in x0..x1 {
                for (s, c) in sum.iter_mut().zip(px[y * a.w + x]) {
                    *s += u32::from(c);
                }
                n += 1;
            }
        }
        let n = n.max(1);
        [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]
    };
    let grid: Vec<[u8; 3]> = (0..th)
        .flat_map(|ty| (0..tw).map(move |tx| (tx, ty)))
        .map(|(tx, ty)| sample(tx, ty))
        .collect();
    let grid = if sextants {
        sharpen(&grid, tw, th)
    } else {
        grid
    };
    let rgb = |c: [u8; 3]| Color::Rgb(c[0], c[1], c[2]);
    (0..rows)
        .map(|r| {
            Line::from(
                (0..cols)
                    .map(|x| {
                        let sub = |i: usize| grid[(r * ky + i / 2) * tw + x * 2 + i % 2];
                        let (g, fg, bg) = if sextants {
                            sextant_cell([sub(0), sub(1), sub(2), sub(3), sub(4), sub(5)])
                        } else {
                            quadrant_cell([sub(0), sub(1), sub(2), sub(3)])
                        };
                        Span::styled(g.to_string(), Style::default().fg(rgb(fg)).bg(rgb(bg)))
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

pub fn draw(
    f: &mut Frame,
    area: Rect,
    view: ClaudeView,
    sessions: &[Claude],
    sel: Option<usize>,
    th: &Theme,
    now: i64,
) {
    let Some(cur) = claude::pick(sessions, sel) else {
        let l = vec![
            Line::styled("nenhuma sessão do Claude rastreada", th.muted()),
            Line::styled(
                "abra o claude dentro do tmux (os hooks gravam o estado)",
                th.muted(),
            ),
        ];
        f.render_widget(Paragraph::new(l).wrap(Wrap { trim: false }), area);
        return;
    };
    let c = &sessions[cur];
    match view {
        ClaudeView::Overview => draw_overview(f, area, c, th),
        ClaudeView::Agent => {
            if !room::draw(f, area, sessions, cur, th, now) {
                // the old Agent Smith portrait is disabled until further notice (`draw_agents` is kept)
                f.render_widget(
                    Paragraph::new(Line::styled("card pequeno demais para a sala", th.muted())),
                    area,
                );
            }
        }
        ClaudeView::Changes => draw_changes(f, area, c, th),
        _ => {
            let l = lines(view, sessions, cur, th, now, (area.width, area.height));
            f.render_widget(Paragraph::new(l).wrap(Wrap { trim: false }), area);
        }
    }
}

/// Lines of the text-only cards.
pub(super) fn lines(
    view: ClaudeView,
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    now: i64,
    (w, h): (u16, u16),
) -> Vec<Line<'static>> {
    let c = &sessions[cur];
    match view {
        ClaudeView::Header => header(c, th),
        ClaudeView::Git => git(c, th),
        ClaudeView::Stack => stack(c, th, w),
        ClaudeView::Context => context(sessions, cur, th, w, h),
        ClaudeView::Model => model(sessions, cur, th, w),
        ClaudeView::Feed => feed(c, th, now, w, h),
        ClaudeView::Map => map(c, th, now, w),
        ClaudeView::Quick => quick(sessions, cur, th, now),
        ClaudeView::Session => session(c, th),
        ClaudeView::Changes => changes(c, th),
        ClaudeView::Agent => agent_text(c, cur, false, 1, th, now, w),
        ClaudeView::Overview => {
            let mut l = header(c, th);
            l.extend(git(c, th));
            l.extend(stack(c, th, w));
            l
        }
    }
}

// ---------- small helpers ----------

fn bold(color: Color) -> Style {
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_string()
    } else {
        text.chars()
            .take(width.saturating_sub(1))
            .chain(std::iter::once('…'))
            .collect()
    }
}

/// `left` and `right` on one line, `right` flush to the edge (when there is room).
fn spread(mut left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: u16) -> Line<'static> {
    let len = |s: &[Span]| s.iter().map(|x| x.content.chars().count()).sum::<usize>();
    let gap = usize::from(width).saturating_sub(len(&left) + len(&right));
    if gap >= 1 {
        left.push(Span::raw(" ".repeat(gap)));
        left.extend(right);
    }
    Line::from(left)
}

/// Work account in the theme's accent, personal in amber, like the statusline's labels.
fn profile_badge(profile: &str, th: &Theme) -> Span<'static> {
    let bg = if profile == "EMPRESA" {
        th.accent
    } else {
        th.warn
    };
    Span::styled(
        format!(" {profile} "),
        Style::default()
            .fg(Color::Black)
            .bg(bg)
            .add_modifier(Modifier::BOLD),
    )
}

fn state_color(state: AgentState, th: &Theme) -> Color {
    match state {
        AgentState::Idle => th.muted,
        AgentState::Working => th.ok,
        AgentState::Attention => th.warn,
        AgentState::Completed => th.accent,
    }
}

fn state_chip(state: AgentState, th: &Theme) -> Span<'static> {
    let label = match state {
        AgentState::Idle => "IDLE",
        AgentState::Working => "WORKING",
        AgentState::Attention => "ATENÇÃO",
        AgentState::Completed => "PRONTO",
    };
    Span::styled(
        format!(" ● {label} "),
        Style::default()
            .fg(Color::Black)
            .bg(state_color(state, th))
            .add_modifier(Modifier::BOLD),
    )
}

fn short_home(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && path.starts_with(&h) => format!("~{}", &path[h.len()..]),
        _ => path.to_string(),
    }
}

pub(super) fn hms(secs: i64) -> String {
    let s = secs.max(0);
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

fn hm(ts: f64) -> String {
    let d = local(ts as i64);
    format!("{:02}:{:02}", d.hour, d.min)
}

/// Green below 60%, amber below 85%, red above.
fn level(pct: f64, th: &Theme) -> Color {
    if pct < 60.0 {
        th.ok
    } else if pct < 85.0 {
        th.warn
    } else {
        th.bad
    }
}

/// Cells in the usage bar, like a small loading indicator.
const BAR_CELLS: usize = 10;

/// Halfway between two colors (orange is not in the theme, so it is made from amber and red).
fn mix(a: Color, b: Color) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => Color::Rgb(
            ((u16::from(r1) + u16::from(r2)) / 2) as u8,
            ((u16::from(g1) + u16::from(g2)) / 2) as u8,
            ((u16::from(b1) + u16::from(b2)) / 2) as u8,
        ),
        _ => a,
    }
}

/// Color of the cell at `idx` (0-based): green, amber, orange, red as the bar nears the limit.
fn cell_color(idx: usize, th: &Theme) -> Color {
    match idx {
        0..=4 => th.ok,
        5..=6 => th.warn,
        7..=8 => mix(th.warn, th.bad),
        _ => th.bad,
    }
}

/// Ten small cells filled by usage; each filled cell takes the color of its position.
fn bar(pct: f64, th: &Theme) -> Vec<Span<'static>> {
    let filled = ((pct.clamp(0.0, 100.0) / 100.0) * BAR_CELLS as f64).round() as usize;
    let mut out: Vec<Span<'static>> = (0..filled)
        .map(|i| Span::styled("▰", Style::default().fg(cell_color(i, th))))
        .collect();
    out.push(Span::styled("▱".repeat(BAR_CELLS - filled), th.muted()));
    out
}

fn tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{}k", n / 1_000),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// Nerd Font icon and brand color of a detected technology (glyphs of the Devicons set).
pub(super) fn tech_icon(name: &str) -> (&'static str, Color) {
    let rgb = |r, g, b| Color::Rgb(r, g, b);
    match name {
        "Rust" => ("\u{e7a8}", rgb(222, 165, 132)),
        "Python" | "Django" | "FastAPI" | "Flask" => ("\u{e73c}", rgb(255, 212, 59)),
        "Ruby" => ("\u{e739}", rgb(204, 52, 45)),
        "Rails" => ("\u{e739}", rgb(204, 0, 0)),
        "PHP" => ("\u{e73d}", rgb(137, 147, 190)),
        "Laravel" => ("\u{e73f}", rgb(255, 45, 32)),
        "Docker" => ("\u{e7b0}", rgb(36, 150, 237)),
        "Java" => ("\u{e738}", rgb(248, 152, 32)),
        "React" => ("\u{e7ba}", rgb(97, 218, 251)),
        "Angular" => ("\u{e753}", rgb(221, 0, 49)),
        "Vue" | "Nuxt" => ("\u{e6a0}", rgb(65, 184, 131)),
        "TypeScript" => ("\u{e628}", rgb(49, 120, 198)),
        "JavaScript" => ("\u{e74e}", rgb(247, 223, 30)),
        "Express" | "NestJS" => ("\u{e719}", rgb(83, 160, 85)),
        "Go" => ("\u{e626}", rgb(0, 173, 216)),
        "PostgreSQL" => ("\u{e76e}", rgb(81, 134, 190)),
        "MySQL" => ("\u{e704}", rgb(0, 150, 190)),
        "Redis" => ("\u{e76d}", rgb(220, 56, 44)),
        "MongoDB" => ("\u{f1c0}", rgb(71, 162, 72)),
        "Tailwind" => ("\u{f121}", rgb(56, 189, 248)),
        "Svelte" => ("\u{f121}", rgb(255, 62, 0)),
        "Next" => ("\u{f121}", rgb(230, 230, 230)),
        _ => ("\u{f121}", rgb(160, 160, 170)),
    }
}

fn chip_width(name: &str) -> usize {
    name.chars().count() + 5
}

/// Technology chips (` icon  Name `), wrapped by hand so a chip is never split between lines.
fn stack(c: &Claude, th: &Theme, width: u16) -> Vec<Line<'static>> {
    if c.snap.stack.is_empty() {
        return vec![Line::styled("não detectada", th.muted())];
    }
    let chip_bg = Style::default().fg(th.text).bg(th.selected_bg);
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut used = 0usize;
    for name in &c.snap.stack {
        let w = chip_width(name) + 1;
        if used + w > usize::from(width) && used > 0 {
            rows.push(Vec::new());
            used = 0;
        }
        let (icon, color) = tech_icon(name);
        let row = rows.last_mut().unwrap();
        row.push(Span::styled(" ", chip_bg));
        row.push(Span::styled(
            icon,
            Style::default().fg(color).bg(th.selected_bg),
        ));
        row.push(Span::styled(
            format!(" {name} "),
            chip_bg.add_modifier(Modifier::BOLD),
        ));
        row.push(Span::raw(" "));
        used += w;
    }
    rows.into_iter()
        .flat_map(|r| [Line::from(r), Line::raw("")])
        .collect()
}

// ---------- cards ----------

fn header(c: &Claude, th: &Theme) -> Vec<Line<'static>> {
    let dash = |s: &str| {
        if s.is_empty() {
            "—".to_string()
        } else {
            s.to_string()
        }
    };
    let mut title = vec![Span::styled("Claude Code", bold(th.accent))];
    if !c.snap.version.is_empty() {
        title.push(Span::styled(format!(" v{}", c.snap.version), th.muted()));
    }
    vec![
        Line::from(title),
        Line::styled(dash(&c.snap.model), Style::default().fg(th.accent2)),
        Line::from(vec![
            Span::styled("\u{f07b} ", Style::default().fg(th.warn)),
            Span::styled(dash(&short_home(&c.snap.cwd)), th.text()),
        ]),
    ]
}

fn git(c: &Claude, th: &Theme) -> Vec<Line<'static>> {
    let s = &c.snap;
    if s.branch.is_empty() {
        return vec![Line::styled("sem repo git", bold(th.bad))];
    }
    let state = if s.dirty == 0 {
        Span::styled("✓ Clean", bold(th.ok))
    } else {
        Span::styled(format!("● Dirty ({})", s.dirty), bold(th.warn))
    };
    vec![
        Line::from(vec![
            Span::styled("\u{e725} ", Style::default().fg(th.accent2)),
            Span::styled(s.branch.clone(), bold(th.accent2)),
        ]),
        Line::from(vec![
            state,
            Span::styled(" · ", th.muted()),
            Span::styled(
                format!("{} commits", s.commits),
                Style::default().fg(th.accent),
            ),
        ]),
    ]
}

fn context(
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    _width: u16,
    height: u16,
) -> Vec<Line<'static>> {
    let two_lines = usize::from(height) >= sessions.len() * 2;
    let mut out = Vec::new();
    for (i, c) in sessions.iter().enumerate() {
        let s = &c.snap;
        let mark = if sessions.len() > 1 && i == cur {
            Span::styled("▸", bold(th.accent))
        } else {
            Span::raw(" ")
        };
        let Some(pct) = s.ctx_pct else {
            out.push(Line::from(vec![
                mark,
                profile_badge(&c.profile, th),
                Span::styled(" ainda não medido", th.muted()),
            ]));
            continue;
        };
        let label = format!(" {pct:>3.0}%");
        let head = 1 + c.profile.chars().count() + 2 + 1;
        let mut l = vec![mark, profile_badge(&c.profile, th), Span::raw(" ")];
        l.extend(bar(pct, th));
        l.push(Span::styled(label, bold(level(pct, th))));
        out.push(Line::from(l));
        if two_lines && s.ctx_size > 0 {
            out.push(Line::styled(
                format!(
                    "{}{} / {} tokens",
                    " ".repeat(head),
                    tokens(s.ctx_used),
                    tokens(s.ctx_size)
                ),
                th.muted(),
            ));
        }
    }
    out
}

fn model(sessions: &[Claude], cur: usize, th: &Theme, _width: u16) -> Vec<Line<'static>> {
    let c = &sessions[cur];
    let s = &c.snap;
    let Some(pct) = s.ctx_pct else {
        return vec![Line::styled("contexto ainda não medido", th.muted())];
    };
    let mut out = Vec::new();
    let mut title = vec![
        Span::styled(format!("{pct:.0}%"), bold(level(pct, th))),
        Span::raw("  "),
    ];
    title.extend(bar(pct, th));
    out.push(Line::from(title));
    if s.ctx_size > 0 {
        out.push(Line::from(vec![
            Span::styled(tokens(s.ctx_used), bold(th.text)),
            Span::styled(" / ", th.muted()),
            Span::styled(format!("{} tokens", tokens(s.ctx_size)), th.muted()),
        ]));
    }
    out.push(Line::raw(""));
    out.push(Line::from(vec![
        Span::styled("Modelo atual: ", Style::default().fg(th.accent2)),
        Span::styled(
            format!(" {} ", if s.model.is_empty() { "—" } else { &s.model }),
            Style::default()
                .fg(th.accent)
                .bg(th.selected_bg)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    if sessions.len() > 1 {
        out.push(Line::from(vec![
            profile_badge(&c.profile, th),
            Span::styled(format!(" {}", c.snap.repo), th.muted()),
        ]));
    }
    out
}

fn phase_color(p: Phase, th: &Theme) -> Color {
    match p {
        Phase::Explore => th.accent2,
        Phase::Implement => th.warn,
        Phase::Test => th.accent,
        Phase::Commit => th.ok,
        Phase::Delegate => th.accent2,
        Phase::Shell | Phase::Other => th.text,
    }
}

fn verb(step: &Step) -> &'static str {
    match (step.tool.as_str(), step.phase) {
        ("Read" | "NotebookRead", _) => "Lendo",
        ("Grep" | "Glob" | "LS", _) => "Buscando",
        ("Edit" | "Write" | "MultiEdit" | "NotebookEdit", _) => "Editando",
        ("Task" | "Agent", _) => "Delegando",
        ("WebFetch" | "WebSearch", _) => "Pesquisando",
        ("Bash", Phase::Test) => "Testando",
        ("Bash", Phase::Commit) => "Commitando",
        ("Bash", _) => "Executando",
        _ => "Usando",
    }
}

/// Last two path components, so a feed line stays readable.
fn short_target(t: &str) -> String {
    let parts: Vec<&str> = t.split('/').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0..=2 => t.to_string(),
        n => format!("…/{}/{}", parts[n - 2], parts[n - 1]),
    }
}

fn feed(c: &Claude, th: &Theme, now: i64, width: u16, height: u16) -> Vec<Line<'static>> {
    let state = c.effective_state(now as f64);
    let w = usize::from(width);
    let mut out = Vec::new();
    if c.request.is_empty() {
        return vec![Line::styled(
            "sem pedido rastreado nesta sessão",
            th.muted(),
        )];
    }
    out.push(Line::from(vec![
        Span::styled("❯ ", bold(th.accent)),
        Span::styled("You  ", bold(th.accent2)),
        Span::styled(cut(&c.request, w.saturating_sub(7)), th.text()),
    ]));
    out.push(Line::raw(""));
    let status = match state {
        AgentState::Working if c.feed.is_empty() => Span::styled(
            " Thinking…",
            Style::default().fg(th.muted).add_modifier(Modifier::ITALIC),
        ),
        AgentState::Working => Span::styled(" trabalhando", th.muted()),
        AgentState::Attention => Span::styled(" aguardando você", bold(th.warn)),
        AgentState::Completed => Span::styled(" terminou", bold(th.ok)),
        AgentState::Idle => Span::styled(" ocioso", th.muted()),
    };
    out.push(Line::from(vec![
        Span::styled("✻ ", bold(th.warn)),
        Span::styled("Claude", bold(th.text)),
        status,
    ]));
    let running = c.running_test.is_some();
    let last = c.feed.len().saturating_sub(1);
    let mut steps: Vec<Line<'static>> = c
        .feed
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let active = state == AgentState::Working && i == last && !running;
            let (mark, color) = if s.failed {
                ("✗", th.bad)
            } else if active {
                (spinner(), th.warn)
            } else {
                ("✓", th.ok)
            };
            Line::from(vec![
                Span::styled(format!("  {mark} "), Style::default().fg(color)),
                Span::styled(verb(s), bold(phase_color(s.phase, th))),
                Span::styled(
                    format!(" {}", cut(&short_target(&s.target), w.saturating_sub(18))),
                    th.text(),
                ),
            ])
        })
        .collect();
    if let Some(cmd) = &c.running_test {
        steps.push(Line::from(vec![
            Span::styled(format!("  {} ", spinner()), Style::default().fg(th.warn)),
            Span::styled("Executando testes", bold(th.accent)),
            Span::styled(format!(" {}", cut(cmd, w.saturating_sub(26))), th.muted()),
        ]));
    }
    // keep the newest steps that fit under the three header lines
    let room = usize::from(height).saturating_sub(out.len());
    let skip = steps.len().saturating_sub(room);
    out.extend(steps.into_iter().skip(skip));
    out
}

fn phase_label(p: Phase) -> &'static str {
    match p {
        Phase::Explore => "Exploração de código",
        Phase::Implement => "Implementação",
        Phase::Test => "Testes",
        Phase::Shell => "Comandos",
        Phase::Commit => "Commits",
        Phase::Delegate => "Subagentes",
        Phase::Other => "Outras ferramentas",
    }
}

fn phase_detail(p: &PhaseInfo, running_test: bool) -> String {
    match p.phase {
        Phase::Explore => format!(
            "Lendo {} arquivos · {} buscas/leituras",
            p.targets.len(),
            p.count
        ),
        Phase::Implement => {
            let names: Vec<&str> = p
                .targets
                .iter()
                .rev()
                .take(3)
                .map(|t| t.rsplit('/').next().unwrap_or(t))
                .collect();
            format!("{} arquivo(s): {}", p.targets.len(), names.join(", "))
        }
        Phase::Test => {
            let mut s = format!("{} execução(ões)", p.count);
            if p.failed > 0 {
                s += &format!(", {} com falha", p.failed);
            }
            if running_test {
                s += " — executando agora";
            }
            s
        }
        Phase::Commit => format!("{} commit(s)", p.count),
        _ => match p.targets.last() {
            Some(t) => format!("{}× · última: {}", p.count, cut(t, 40)),
            None => format!("{}×", p.count),
        },
    }
}

fn map(c: &Claude, th: &Theme, now: i64, width: u16) -> Vec<Line<'static>> {
    let state = c.effective_state(now as f64);
    if c.request.is_empty() {
        return vec![Line::styled(
            "sem pedido rastreado nesta sessão",
            th.muted(),
        )];
    }
    let at = c.request_ts.map(hm).unwrap_or_default();
    let mut out = vec![
        spread(
            vec![Span::styled("● Sua solicitação", bold(th.accent2))],
            vec![Span::styled(at, th.muted())],
            width,
        ),
        Line::styled(format!("│ {}", cut(&c.request, 60)), th.muted()),
    ];
    let last = c.phases.len().saturating_sub(1);
    for (i, p) in c.phases.iter().enumerate() {
        let testing = p.phase == Phase::Test && c.running_test.is_some();
        let active = testing || (i == last && state == AgentState::Working);
        let (mark, color) = if active {
            ("●", th.warn)
        } else if p.failed > 0 && p.phase == Phase::Test {
            ("✗", th.bad)
        } else {
            ("●", th.ok)
        };
        let tag = if active {
            Span::styled("  Em andamento", Style::default().fg(th.warn))
        } else {
            Span::raw("")
        };
        out.push(Line::from(vec![
            Span::styled("│", th.muted()),
            Span::raw(" "),
            Span::styled(mark, Style::default().fg(color)),
            Span::styled(
                format!(" {}", phase_label(p.phase)),
                bold(phase_color(p.phase, th)),
            ),
            tag,
        ]));
        out.push(Line::styled(
            format!("│   {}", phase_detail(p, testing)),
            th.muted(),
        ));
    }
    if let Some(a) = &c.attention {
        out.push(Line::from(vec![
            Span::styled("└ ❗ ", bold(th.warn)),
            Span::styled(cut(a, 50), th.text()),
        ]));
    }
    out.push(Line::styled(
        "atividades observadas pelos hooks",
        Style::default().fg(th.muted).add_modifier(Modifier::ITALIC),
    ));
    out
}

fn row(
    icon: &str,
    color: Color,
    label: &str,
    value: Vec<Span<'static>>,
    th: &Theme,
) -> Line<'static> {
    let mut l = vec![
        Span::styled(format!("{icon} "), bold(color)),
        Span::styled(format!("{label}: "), Style::default().fg(th.accent2)),
    ];
    l.extend(value);
    Line::from(l)
}

fn quick(sessions: &[Claude], cur: usize, th: &Theme, now: i64) -> Vec<Line<'static>> {
    let c = &sessions[cur];
    let tests = if let Some(cmd) = &c.running_test {
        row(
            "⏳",
            th.warn,
            "Testes",
            vec![Span::styled(
                format!("rodando {}", cut(cmd, 28)),
                Style::default().fg(th.warn),
            )],
            th,
        )
    } else if let Some(t) = &c.last_test {
        let (mark, color, word) = if t.failed {
            ("✗", th.bad, "falhou")
        } else {
            ("✓", th.ok, "passou")
        };
        row(
            mark,
            color,
            "Testes",
            vec![
                Span::styled(word, bold(color)),
                Span::styled(format!(" · {}", hm(t.ts)), th.muted()),
            ],
            th,
        )
    } else {
        row(
            "○",
            th.muted,
            "Testes",
            vec![Span::styled("nenhum executado", th.muted())],
            th,
        )
    };
    let subs = if c.subagents > 0 {
        row(
            "⚙",
            th.warn,
            "Subagentes",
            vec![Span::styled(
                format!("{} ativo(s)", c.subagents),
                bold(th.warn),
            )],
            th,
        )
    } else {
        row(
            "✓",
            th.ok,
            "Subagentes",
            vec![Span::styled("nenhum", th.muted())],
            th,
        )
    };
    let _ = now;
    let attention = match &c.attention {
        Some(a) => row(
            "❗",
            th.warn,
            "Atenção",
            vec![Span::styled(cut(a, 32), th.text())],
            th,
        ),
        None => row(
            "✓",
            th.ok,
            "Atenção",
            vec![Span::styled("nada pendente", th.muted())],
            th,
        ),
    };
    let work = sessions.iter().filter(|s| s.profile == "EMPRESA").count();
    vec![
        tests,
        subs,
        row(
            "✓",
            th.ok,
            "Commits",
            vec![
                Span::styled(c.snap.commits.to_string(), bold(th.accent)),
                Span::styled(" na sessão", th.muted()),
            ],
            th,
        ),
        attention,
        row(
            "◷",
            th.accent,
            "Sessões",
            vec![Span::styled(
                format!(
                    "{} · {} empresa · {} pessoal",
                    sessions.len(),
                    work,
                    sessions.len() - work
                ),
                th.text(),
            )],
            th,
        ),
    ]
}

fn session(c: &Claude, th: &Theme) -> Vec<Line<'static>> {
    let (start, active, last) = match (c.first_ts, c.last_ts) {
        (Some(a), Some(b)) => {
            let d = local(b as i64);
            (
                hm(a),
                hms((b - a) as i64),
                format!("{:02}:{:02}:{:02}", d.hour, d.min, d.sec),
            )
        }
        _ => ("—".into(), "—".into(), "—".into()),
    };
    let kv = |icon: &str, color: Color, label: &str, v: String| {
        row(icon, color, label, vec![Span::styled(v, bold(th.text))], th)
    };
    vec![
        kv("◷", th.accent, "Início", start),
        kv("⧗", th.warn, "Tempo ativo", active),
        kv(
            "◆",
            th.accent2,
            "Modelo",
            if c.snap.model.is_empty() {
                "—".into()
            } else {
                c.snap.model.clone()
            },
        ),
        kv("✉", th.ok, "Interações", c.interactions.to_string()),
        kv("⚡", th.warn, "Última atividade", last),
    ]
}

fn changes(c: &Claude, th: &Theme) -> Vec<Line<'static>> {
    let s = &c.snap;
    let row = |sign: &str, n: usize, label: &str, color: Color| {
        Line::from(vec![
            Span::styled(format!("{sign} {n:<5}"), bold(color)),
            Span::styled(label.to_string(), th.text()),
        ])
    };
    vec![
        row("+", s.added, "arquivos adicionados", th.ok),
        row("~", s.modified, "arquivos modificados", th.warn),
        row("-", s.removed, "arquivos removidos", th.bad),
        row("+", s.ins, "linhas adicionadas", th.ok),
        row("-", s.del, "linhas removidas", th.bad),
    ]
}

// ---------- cards with their own layout ----------

/// `idx` is the position in the session list (EMPRESA first, then PESSOAL, then pane): shown as `#N` so agents can be told apart.
fn agent_text(
    c: &Claude,
    idx: usize,
    selected: bool,
    total: usize,
    th: &Theme,
    now: i64,
    width: u16,
) -> Vec<Line<'static>> {
    let state = c.effective_state(now as f64);
    let w = usize::from(width);
    let mark = if total > 1 && selected {
        Span::styled("▸ ", bold(th.accent))
    } else {
        Span::raw("")
    };
    let doing = match state {
        AgentState::Working if !c.tool.is_empty() => {
            Span::styled(format!("{} {}", spinner(), c.tool), bold(th.ok))
        }
        AgentState::Working => Span::styled(format!("{} trabalhando…", spinner()), bold(th.ok)),
        AgentState::Attention => Span::styled(
            cut(c.attention.as_deref().unwrap_or("precisa de você"), w),
            bold(th.warn),
        ),
        AgentState::Completed => Span::styled("terminou o pedido", bold(th.accent)),
        AgentState::Idle => Span::styled("ocioso", th.muted()),
    };
    let since = c
        .request_ts
        .map_or_else(|| "—".to_string(), |t| hms(now - t as i64));
    let num = |n: usize| Span::styled(n.to_string(), bold(th.accent));
    let mut head = Line::from(vec![
        mark,
        Span::styled(format!("#{} ", idx + 1), bold(th.accent)),
        profile_badge(&c.profile, th),
        Span::raw(" "),
        state_chip(state, th),
    ]);
    // the pane id goes after the chip only when it fits
    let pane = format!(" · pane {}", c.pane.trim_start_matches('%'));
    if head.width() + pane.chars().count() <= w {
        head.push_span(Span::styled(pane, th.muted()));
    }
    let mut out = vec![head, Line::from(doing)];
    if !c.request.is_empty() {
        out.push(Line::styled(
            format!("“{}”", cut(&c.request, w.saturating_sub(2))),
            Style::default().fg(th.muted).add_modifier(Modifier::ITALIC),
        ));
    }
    out.push(Line::from(vec![
        num(c.files_read + c.files_changed),
        Span::styled(" arq · ", th.muted()),
        num(c.tools),
        Span::styled(" tools · ", th.muted()),
        Span::styled(since, Style::default().fg(th.accent2)),
    ]));
    if c.subagents > 0 {
        out.push(Line::styled(
            format!("⚙ {} subagente(s) trabalhando", c.subagents),
            bold(th.warn),
        ));
    } else if !c.snap.branch.is_empty() {
        let room = w.saturating_sub(c.snap.repo.chars().count() + 1);
        out.push(Line::from(vec![
            Span::styled(c.snap.repo.clone(), Style::default().fg(th.accent)),
            Span::styled(":", th.muted()),
            Span::styled(cut(&c.snap.branch, room), Style::default().fg(th.accent2)),
        ]));
    }
    out
}

#[allow(dead_code)] // disabled: the room replaced it
/// One Agent Smith per session, side by side with its state; the portrait shrinks as sessions are added.
fn draw_agents(f: &mut Frame, area: Rect, sessions: &[Claude], cur: usize, th: &Theme, now: i64) {
    let n = sessions.len();
    // a lone agent gets the big portrait, but never at the cost of hiding it: the portrait shrinks until it fits the
    // card in both width and height (a block taller than the card is not drawn at all)
    let sizes: &[usize] = if n == 1 { &[16, 14, 12, 10] } else { &[12, 10] };
    let fits = |c: usize| {
        usize::from(area.width) >= c + 22 && portrait_rows(c).max(5) <= usize::from(area.height)
    };
    let cols = sizes.iter().copied().find(|&c| fits(c)).unwrap_or(sizes[0]);
    let rows = portrait_rows(cols);
    let show_art = fits(cols) && rows > 0;
    let block_h = if show_art { rows.max(5) } else { 5 } as u16;
    // one agent gets breathing room; several stack tight so more of them fit
    let gap = u16::from(n == 1);
    let ms = now_ms();
    // when not every session fits, the window follows the selected one (`h`/`l`) instead of sticking to the first
    let fit = usize::from((area.height + gap) / (block_h + gap)).max(1);
    let first = (cur + 1).saturating_sub(fit).min(n.saturating_sub(fit));
    let mut y = area.y;
    let mut shown = 0;
    for (i, c) in sessions.iter().enumerate().skip(first) {
        // the first agent is always drawn, clipped when the card is shorter than a block: never an empty card
        if y + block_h > area.y + area.height && shown > 0 {
            break;
        }
        let block = Rect::new(area.x, y, area.width, block_h.min(area.y + area.height - y));
        let text_area = if show_art {
            let [art, text] =
                Layout::horizontal([Constraint::Length(cols as u16 + 2), Constraint::Min(0)])
                    .areas(block);
            let state = c.effective_state(now as f64);
            let frame = frame_index(state, ms, 4);
            f.render_widget(
                Paragraph::new(portrait_lines(state, frame, cols, rows, accent_hue(th))),
                art,
            );
            text
        } else {
            block
        };
        let l = agent_text(c, i, i == cur, n, th, now, text_area.width);
        // no wrap: a block is a fixed number of rows, so a long line is cut instead of pushing the next ones out
        f.render_widget(Paragraph::new(l), text_area);
        y += block_h + gap;
        shown += 1;
    }
    if shown < n && y < area.y + area.height {
        let r = Rect::new(area.x, y, area.width, 1);
        f.render_widget(
            Paragraph::new(Line::styled(
                format!("+{} sessão(ões) fora da tela", n - shown),
                th.muted(),
            )),
            r,
        );
    }
}

/// Logo, version/model/directory | branch and state | stack chips, in one bar.
fn draw_overview(f: &mut Frame, area: Rect, c: &Claude, th: &Theme) {
    // the claude and git columns scale with the bar so a long directory or branch keeps its room; the chips take the rest
    let left_w = (area.width * 36 / 100).clamp(28, 46);
    let git_w = (area.width * 30 / 100).clamp(26, 40).min(area.width / 3);
    let [left, sep1, mid, sep2, right] = Layout::horizontal([
        Constraint::Length(left_w),
        Constraint::Length(1),
        Constraint::Length(git_w),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    // content vertically centered in the bar
    let center = |r: Rect, n: u16| -> Rect {
        let off = r.height.saturating_sub(n) / 2;
        Rect::new(r.x, r.y + off, r.width, r.height - off)
    };
    let mut rule = |r: Rect| {
        let l: Vec<Line> = (0..r.height)
            .map(|_| Line::styled("│", th.muted()))
            .collect();
        f.render_widget(Paragraph::new(l), r);
    };
    rule(sep1);
    rule(sep2);
    f.render_widget(Paragraph::new(header(c, th)), center(left, 3));
    f.render_widget(Paragraph::new(git(c, th)), center(mid, 2));
    let chips = stack(c, th, right.width.saturating_sub(1));
    let n = chips.len() as u16;
    let inner = Rect::new(
        right.x + 1,
        right.y,
        right.width.saturating_sub(1),
        right.height,
    );
    f.render_widget(Paragraph::new(chips), center(inner, n));
}

/// Bars of `data` (`rows` text rows tall), newest on the right: eighth-block heights.
pub(super) fn chart_lines(
    data: &[u32],
    rows: usize,
    color: Color,
    dim: Color,
) -> Vec<Line<'static>> {
    const EIGHTHS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
    let max = data.iter().copied().max().unwrap_or(0).max(1) as usize;
    (0..rows)
        .map(|r| {
            // row 0 is the top: it shows the part of each bar above `rows - 1 - r` full rows
            let below = rows - 1 - r;
            let spans: Vec<Span<'static>> = data
                .iter()
                .map(|&v| {
                    let eighths = v as usize * rows * 8 / max;
                    let part = eighths.saturating_sub(below * 8).min(8);
                    if v == 0 && below == 0 {
                        Span::styled("▁", Style::default().fg(dim))
                    } else {
                        Span::styled(EIGHTHS[part], Style::default().fg(color))
                    }
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

fn draw_changes(f: &mut Frame, area: Rect, c: &Claude, th: &Theme) {
    let chart_w = BUCKETS as u16;
    if area.width < 30 + chart_w + 2 || area.height < 3 {
        f.render_widget(Paragraph::new(changes(c, th)), area);
        return;
    }
    let [text, chart] =
        Layout::horizontal([Constraint::Min(30), Constraint::Length(chart_w + 1)]).areas(area);
    f.render_widget(Paragraph::new(changes(c, th)), text);
    let rows = usize::from(area.height).min(5);
    let r = Rect::new(
        chart.x + 1,
        chart.y + area.height.saturating_sub(rows as u16),
        chart_w,
        rows as u16,
    );
    f.render_widget(
        Paragraph::new(chart_lines(&c.activity, rows, th.ok, th.muted)),
        r,
    );
}

#[cfg(test)]
mod tests;
