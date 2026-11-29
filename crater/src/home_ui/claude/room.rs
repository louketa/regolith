//! The office: one pixel-art room per account (work / personal), one desk per session. Everything is drawn in code on a
//! small canvas of RGB pixels and printed with half blocks (two pixels per text row), so it works in any terminal.
//!
//! `h`/`l` move between sessions, so the room on screen is the one of the selected session's account.

use super::{bold, cut, frame_index, hms, now_ms, profile_badge, spread, state_chip};
use crate::home_src::claude::{AgentState, Claude};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

pub(super) type Px = [u8; 3];

/// Width in pixels of the space of one desk.
const SLOT: usize = 16;
/// Most desks drawn side by side.
const MAX_SLOTS: usize = 4;
/// Smallest and biggest room, in text rows (two pixel rows each).
const MIN_ROWS: usize = 6;
const MAX_ROWS: usize = 9;

const SKIN: Px = [240, 190, 150];
const SKIN_SHADE: Px = [190, 140, 110];
const HAIR: Px = [45, 36, 40];
const DESK_TOP: Px = [196, 146, 92];
const DESK_FRONT: Px = [140, 98, 60];
const DESK_DARK: Px = [104, 70, 44];
const BEZEL: Px = [38, 42, 52];
const KEYS: Px = [170, 176, 186];
const WHITE: Px = [240, 244, 250];
const GREEN: Px = [61, 214, 140];
const AMBER: Px = [245, 165, 36];
const CONFETTI: [Px; 5] = [
    [240, 80, 110],
    [245, 165, 36],
    [61, 214, 140],
    [96, 165, 250],
    [200, 120, 240],
];

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Px>,
}

impl Canvas {
    fn new(w: usize, h: usize, c: Px) -> Self {
        Self {
            w,
            h,
            px: vec![c; w * h],
        }
    }

    fn set(&mut self, x: i32, y: i32, c: Px) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Px) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }

    /// Upper half block per cell: foreground = upper pixel, background = lower one.
    fn lines(&self) -> Vec<Line<'static>> {
        let rgb = |c: Px| Color::Rgb(c[0], c[1], c[2]);
        (0..self.h / 2)
            .map(|r| {
                Line::from(
                    (0..self.w)
                        .map(|x| {
                            let (top, bot) = (
                                self.px[2 * r * self.w + x],
                                self.px[(2 * r + 1) * self.w + x],
                            );
                            Span::styled("▀", Style::default().fg(rgb(top)).bg(rgb(bot)))
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect()
    }
}

/// The two rooms: colors of the walls, the floor and the shirts of whoever works there.
pub(super) struct Look {
    wall: Px,
    wall_alt: Px,
    base: Px,
    floor: Px,
    floor_alt: Px,
    pub(super) shirt: Px,
}

pub(super) fn look(profile: &str) -> Look {
    if profile == "EMPRESA" {
        Look {
            wall: [44, 54, 78],
            wall_alt: [50, 61, 88],
            base: [28, 34, 52],
            floor: [70, 78, 96],
            floor_alt: [62, 70, 88],
            shirt: [80, 140, 230],
        }
    } else {
        Look {
            wall: [96, 62, 66],
            wall_alt: [104, 68, 72],
            base: [66, 42, 44],
            floor: [150, 106, 70],
            floor_alt: [138, 96, 62],
            shirt: [240, 150, 60],
        }
    }
}

pub(super) fn rgb_of(c: Color) -> Px {
    match c {
        Color::Rgb(r, g, b) => [r, g, b],
        _ => WHITE,
    }
}

/// Wall and floor: the wall has faint stripes, the floor is a carpet (work) or planks (personal).
fn background(cv: &mut Canvas, lk: &Look, work: bool) {
    let (w, h) = (cv.w as i32, cv.h as i32);
    let floor_top = h - 3;
    for y in 0..h {
        for x in 0..w {
            let c = if y < floor_top - 1 {
                if (x / 4) % 2 == 0 {
                    lk.wall
                } else {
                    lk.wall_alt
                }
            } else if y == floor_top - 1 {
                lk.base
            } else if work {
                if (x / 3 + y) % 2 == 0 {
                    lk.floor
                } else {
                    lk.floor_alt
                }
            } else if (x + y * 5) % 11 == 0 {
                lk.floor_alt
            } else if y % 2 == 0 {
                lk.floor
            } else {
                lk.floor_alt
            };
            cv.set(x, y, c);
        }
    }
}

/// Window, picture and plant: only where there is free wall above the monitors.
fn decor(cv: &mut Canvas, slot_x: &[i32], dt: i32, work: bool) {
    let free = dt - 7;
    if free >= 4 {
        for (i, &x0) in slot_x.iter().enumerate() {
            let (x, y) = (x0 + 4, 1);
            if i % 2 == 0 {
                // window with a sky and a frame
                cv.rect(x - 1, y - 1, 9, free.min(6) + 1, [220, 224, 232]);
                cv.rect(
                    x,
                    y,
                    7,
                    free.min(6) - 1,
                    if work {
                        [120, 180, 240]
                    } else {
                        [250, 190, 120]
                    },
                );
                cv.rect(x + 3, y, 1, free.min(6) - 1, [220, 224, 232]);
            } else {
                // framed picture
                cv.rect(x, y, 7, free.min(5), [190, 150, 90]);
                cv.rect(
                    x + 1,
                    y + 1,
                    5,
                    free.min(5) - 2,
                    if work {
                        [90, 120, 170]
                    } else {
                        [150, 190, 130]
                    },
                );
            }
        }
    }
    // plant in the first free side margin
    if let Some(&first) = slot_x.first().filter(|&&x| x >= 6) {
        let (px, base) = (first / 2 - 1, cv.h as i32 - 3);
        cv.rect(px, base - 1, 3, 3, [150, 90, 60]);
        cv.rect(px, base - 4, 3, 3, [60, 160, 90]);
        cv.set(px + 1, base - 5, [90, 190, 110]);
    }
}

/// One desk: the worker, the monitor and what the state looks like. `f` is the animation frame (0..4).
fn desk(
    cv: &mut Canvas,
    x0: i32,
    dt: i32,
    (state, f, selected): (AgentState, usize, bool),
    lk: &Look,
    accent: Px,
) {
    let f = f as i32;
    let state_px = match state {
        AgentState::Idle => [130, 138, 152],
        AgentState::Working => GREEN,
        AgentState::Attention => AMBER,
        AgentState::Completed => [96, 165, 250],
    };
    // desk: top surface, front, and the nameplate colored by the state
    cv.rect(x0, dt, SLOT as i32, 2, DESK_TOP);
    cv.rect(x0, dt + 2, SLOT as i32, 3, DESK_FRONT);
    cv.rect(x0, dt + 2, SLOT as i32, 1, DESK_DARK);
    cv.rect(x0 + 6, dt + 3, 4, 1, state_px);
    if selected {
        cv.rect(x0, cv.h as i32 - 1, SLOT as i32, 1, accent);
    }

    // monitor
    cv.rect(x0 + 8, dt - 6, 8, 5, BEZEL);
    cv.rect(x0 + 11, dt - 1, 2, 1, BEZEL);
    let (sx, sy) = (x0 + 9, dt - 5);
    let screen = |cv: &mut Canvas, bg: Px| cv.rect(sx, sy, 6, 3, bg);
    match state {
        AgentState::Working => {
            screen(cv, [18, 26, 38]);
            for row in 0..3 {
                for col in 0..6 {
                    // scrolling "code": gaps and colors shift with the frame
                    let k = (col + row * 2 + f * if row % 2 == 0 { 1 } else { 2 }) % 6;
                    if k != 0 && k != 3 {
                        cv.set(
                            sx + col,
                            sy + row,
                            if (row + col / 3) % 2 == 0 {
                                GREEN
                            } else {
                                [96, 165, 250]
                            },
                        );
                    }
                }
            }
        }
        AgentState::Idle => {
            screen(cv, [20, 24, 36]);
            if f % 2 == 0 {
                cv.set(sx, sy, [90, 100, 130]);
            }
        }
        AgentState::Attention => {
            screen(
                cv,
                if f % 2 == 0 {
                    [170, 50, 56]
                } else {
                    [214, 150, 30]
                },
            );
            cv.rect(sx + 2, sy, 2, 2, WHITE);
            cv.rect(sx + 2, sy + 2, 2, 1, WHITE);
        }
        AgentState::Completed => {
            screen(cv, [28, 120, 80]);
            for (cx, cy) in [(1, 1), (2, 2), (3, 1), (4, 0)] {
                cv.set(sx + cx, sy + cy, WHITE);
            }
        }
    }
    cv.rect(x0 + 7, dt, 4, 1, KEYS);

    // the worker: head, shirt, hands
    let down = i32::from(state == AgentState::Idle);
    let head_y = dt - 6 + down;
    cv.rect(x0 + 2, head_y, 4, 1, HAIR);
    cv.rect(x0 + 2, head_y + 1, 4, 2, SKIN);
    cv.rect(x0 + 1, dt - 3, 6, 3, lk.shirt);
    match state {
        AgentState::Idle => {
            // closed eyes, drifting "z"
            cv.set(x0 + 3, head_y + 1, SKIN_SHADE);
            cv.set(x0 + 5, head_y + 1, SKIN_SHADE);
            cv.set(x0 + 6 + f % 2, dt - 8 - f / 2, WHITE);
            cv.set(x0 + 7, dt - 1, SKIN);
        }
        AgentState::Working => {
            cv.set(x0 + 3, head_y + 1, HAIR);
            cv.set(x0 + 5, head_y + 1, HAIR);
            // typing: the two hands cross the keyboard in opposite phases
            cv.set(x0 + 7 + f % 3, dt - 1, SKIN);
            cv.set(x0 + 9 - f % 3, dt - 1, SKIN);
        }
        AgentState::Attention => {
            cv.set(x0 + 3, head_y + 1, HAIR);
            cv.set(x0 + 5, head_y + 1, HAIR);
            cv.set(x0 + 4, head_y + 2, SKIN_SHADE);
            // waving arm and the "!" bubble
            let wave = f % 2;
            cv.rect(x0 + 7, dt - 3, 1, 2, lk.shirt);
            cv.set(x0 + 7 + wave, dt - 4, SKIN);
            cv.rect(x0 + 6, dt - 9, 1, 2, AMBER);
            cv.set(x0 + 6, dt - 6, AMBER);
        }
        AgentState::Completed => {
            cv.set(x0 + 3, head_y + 1, HAIR);
            cv.set(x0 + 5, head_y + 1, HAIR);
            cv.rect(x0 + 3, head_y + 2, 2, 1, [150, 70, 70]);
            // both arms up and confetti falling over the wall
            cv.rect(x0, dt - 3, 1, 2, lk.shirt);
            cv.rect(x0 + 7, dt - 3, 1, 2, lk.shirt);
            cv.set(x0, dt - 4, SKIN);
            cv.set(x0 + 7, dt - 4, SKIN);
            for i in 0..6 {
                let cx = x0 + (i * 5 + 3) % SLOT as i32;
                let cy = (i * 3 + f * 2) % (dt - 1).max(1);
                cv.set(cx, cy, CONFETTI[i as usize % CONFETTI.len()]);
            }
        }
    }
}

/// Left edge of each desk: the desks are centered in the room.
fn slot_xs(cols: usize, n: usize) -> Vec<i32> {
    let start = ((cols as i32 - (n * SLOT) as i32) / 2).max(0);
    (0..n).map(|i| start + (i * SLOT) as i32).collect()
}

/// Subagents of a session: small drones hovering over its worker, one per subagent (up to 3), bobbing in turns.
/// Only drawn when there is wall above the worker's head; the count is always in the desk's line too.
fn drones(cv: &mut Canvas, x0: i32, dt: i32, n: usize, ms: u64) {
    const BODY: Px = [150, 160, 184];
    const DARK: Px = [92, 100, 124];
    for k in 0..n.min(3) {
        let bob = ((ms / 300) as usize + k) % 2;
        let (x, y) = (x0 + 1 + k as i32 * 4, dt - 9 + bob as i32);
        cv.rect(x, y, 3, 1, BODY);
        cv.rect(x, y + 1, 3, 1, DARK);
        cv.set(
            x + 1,
            y + 1,
            if (ms / 150 + k as u64).is_multiple_of(2) {
                GREEN
            } else {
                WHITE
            },
        );
        cv.set(x + 1, y - 1, DARK);
    }
}

/// Pixel size of a room `cols` text columns wide and `rows` text rows tall.
fn scene(
    profile: &str,
    cols: usize,
    rows: usize,
    agents: &[(AgentState, bool)],
    ms: u64,
    accent: Px,
) -> Canvas {
    let lk = look(profile);
    let work = profile == "EMPRESA";
    let mut cv = Canvas::new(cols, rows * 2, lk.wall);
    background(&mut cv, &lk, work);
    let dt = cv.h as i32 - 6;
    let slot_x = slot_xs(cols, agents.len());
    decor(&mut cv, &slot_x, dt, work);
    for (&x0, &(state, selected)) in slot_x.iter().zip(agents) {
        desk(
            &mut cv,
            x0,
            dt,
            (state, frame_index(state, ms, 4), selected),
            &lk,
            accent,
        );
    }
    cv
}

pub(super) fn doing(c: &Claude, state: AgentState, th: &Theme) -> Span<'static> {
    match state {
        AgentState::Working if !c.tool.is_empty() => Span::styled(c.tool.clone(), bold(th.ok)),
        AgentState::Working => Span::styled("trabalhando", bold(th.ok)),
        AgentState::Attention => Span::styled(
            c.attention
                .clone()
                .unwrap_or_else(|| "precisa de você".into()),
            bold(th.warn),
        ),
        AgentState::Completed => Span::styled("terminou o pedido", bold(th.accent)),
        AgentState::Idle => Span::styled("ocioso", th.muted()),
    }
}

/// One line per desk: marker, number, state chip, what it is doing, time (and the subagents).
fn desk_rows(
    f: &mut Frame,
    area: Rect,
    shown: &[usize],
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    now: i64,
) {
    let w = usize::from(area.width);
    for (y, &i) in (area.y..).zip(shown) {
        let c = &sessions[i];
        let state = c.effective_state(now as f64);
        let mark = if sessions.len() > 1 && i == cur {
            Span::styled("▸", bold(th.accent))
        } else {
            Span::raw(" ")
        };
        let since = c
            .request_ts
            .map_or_else(|| "—".to_string(), |t| hms(now - t as i64));
        let mut l = vec![
            mark,
            Span::styled(format!("#{} ", i + 1), bold(th.accent)),
            state_chip(state, th),
            Span::raw(" "),
        ];
        let used: usize = l.iter().map(|s| s.content.chars().count()).sum();
        let tail = if c.subagents > 0 {
            format!(" · {since} · ⚙{}", c.subagents)
        } else {
            format!(" · {since}")
        };
        let room = w.saturating_sub(used + tail.chars().count());
        let d = doing(c, state, th);
        let text = cut(d.content.as_ref(), room);
        l.push(Span::styled(text, d.style));
        l.push(Span::styled(
            tail,
            Style::default()
                .fg(th.accent2)
                .remove_modifier(Modifier::BOLD),
        ));
        f.render_widget(
            Paragraph::new(Line::from(l)),
            Rect::new(area.x, y, area.width, 1),
        );
    }
}

static MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Which view of the agents is on: 0 = 3D room, 1 = isometric room, 2 = one room per account.
/// `HUB_ROOM=3d|iso|room` picks the first, `e` cycles.
fn mode() -> u8 {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let m = match std::env::var("HUB_ROOM").as_deref().map(str::trim) {
            Ok("iso") => 1,
            Ok("room") => 2,
            _ => 0,
        };
        MODE.store(m, std::sync::atomic::Ordering::Relaxed);
    });
    MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The 3D room is the view on (the only one with a focus mode).
pub(crate) fn is_3d() -> bool {
    mode() == 0
}

/// `e` on a Claude card: 3D room -> isometric room -> room per account.
pub(crate) fn toggle_iso() {
    let m = mode();
    MODE.store((m + 1) % 3, std::sync::atomic::Ordering::Relaxed);
}

/// The isometric variant: every session of both accounts in one small room.
fn draw_iso(
    f: &mut Frame,
    area: Rect,
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    now: i64,
) -> bool {
    let slots = sessions.len().min(ISO_MAX);
    let first = (cur + 1).saturating_sub(slots).min(sessions.len() - slots);
    let shown: Vec<usize> = (first..first + slots).collect();
    if usize::from(area.width) < 28 || usize::from(area.height) < 1 + ISO_ROWS {
        return false;
    }
    let mut left = Vec::new();
    for r in ["EMPRESA", "PESSOAL"] {
        left.push(profile_badge(r, th));
        left.push(Span::raw(" "));
    }
    let right = if sessions.len() > 1 {
        vec![Span::styled("h/l troca", th.muted())]
    } else {
        Vec::new()
    };
    f.render_widget(
        Paragraph::new(spread(left, right, area.width)),
        Rect::new(area.x, area.y, area.width, 1),
    );
    let ms = now_ms();
    let agents: Vec<(&str, AgentState, bool, usize)> = shown
        .iter()
        .map(|&i| {
            (
                sessions[i].profile.as_str(),
                sessions[i].effective_state(now as f64),
                i == cur,
                sessions[i].subagents,
            )
        })
        .collect();
    let cv = iso_scene(usize::from(area.width), &agents, ms, rgb_of(th.accent));
    f.render_widget(
        Paragraph::new(cv.lines()),
        Rect::new(area.x, area.y + 1, area.width, ISO_ROWS as u16),
    );
    let rest = Rect::new(
        area.x,
        area.y + 1 + ISO_ROWS as u16,
        area.width,
        area.height,
    );
    let lines = (usize::from(area.height) - 1 - ISO_ROWS).min(shown.len());
    desk_rows(f, rest, &shown[..lines], sessions, cur, th, now);
    true
}

/// Draws the room of the selected session's account; `false` when the card is too small (the caller falls back).
pub(super) fn draw(
    f: &mut Frame,
    area: Rect,
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    now: i64,
) -> bool {
    let m = mode();
    if m == 0 && super::room3d::draw(f, area, sessions, cur, th, now) {
        return true;
    }
    if m <= 1 && draw_iso(f, area, sessions, cur, th, now) {
        return true;
    }
    let profile = sessions[cur].profile.as_str();
    let idxs: Vec<usize> = (0..sessions.len())
        .filter(|&i| sessions[i].profile == profile)
        .collect();
    let slots = idxs
        .len()
        .min((usize::from(area.width) / SLOT).clamp(1, MAX_SLOTS));
    let pos = idxs.iter().position(|&i| i == cur).unwrap_or(0);
    let first = (pos + 1).saturating_sub(slots).min(idxs.len() - slots);
    let shown = &idxs[first..first + slots];
    let avail = usize::from(area.height);
    if usize::from(area.width) < SLOT || avail < 1 + MIN_ROWS {
        return false;
    }
    let lines = (avail - 1 - MIN_ROWS).min(shown.len());
    let rows = (avail - 1 - lines).min(MAX_ROWS);
    let w = usize::from(area.width);

    // header: the rooms, the current one as a badge
    let mut rooms: Vec<&str> = Vec::new();
    for c in sessions {
        if !rooms.contains(&c.profile.as_str()) {
            rooms.push(c.profile.as_str());
        }
    }
    let mut left = Vec::new();
    for r in &rooms {
        if *r == profile {
            left.push(profile_badge(r, th));
        } else {
            left.push(Span::styled(format!(" {r} "), th.muted()));
        }
        left.push(Span::raw(" "));
    }
    let mut right = Vec::new();
    if shown.len() < idxs.len() {
        right.push(Span::styled(
            format!("+{} fora da sala  ", idxs.len() - shown.len()),
            th.muted(),
        ));
    }
    if rooms.len() > 1 || sessions.len() > 1 {
        right.push(Span::styled("h/l troca", th.muted()));
    }
    let header = spread(left, right, area.width);
    f.render_widget(
        Paragraph::new(header),
        Rect::new(area.x, area.y, area.width, 1),
    );

    let agents: Vec<(AgentState, bool)> = shown
        .iter()
        .map(|&i| (sessions[i].effective_state(now as f64), i == cur))
        .collect();
    let ms = now_ms();
    let mut cv = scene(profile, w, rows, &agents, ms, rgb_of(th.accent));
    let dt = cv.h as i32 - 6;
    for (&x0, &i) in slot_xs(w, shown.len()).iter().zip(shown) {
        drones(&mut cv, x0, dt, sessions[i].subagents, ms);
    }
    f.render_widget(
        Paragraph::new(cv.lines()),
        Rect::new(area.x, area.y + 1, area.width, rows as u16),
    );

    let rest = Rect::new(area.x, area.y + 1 + rows as u16, area.width, area.height);
    desk_rows(f, rest, &shown[..lines], sessions, cur, th, now);
    true
}

// ---------- isometric room: every session of both accounts in one small room ----------

/// Tiles per side of the isometric floor; each tile is 8x4 pixels.
const ISO_N: i32 = 3;
/// Rows of the isometric room (two pixel rows each).
const ISO_ROWS: usize = 9;
/// Most desks in the isometric room (they share one diagonal of the floor).
const ISO_MAX: usize = 3;

fn mix_px(a: Px, b: Px, t: f32) -> Px {
    let m = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Filled diamond of half-sizes `hw` x `hh` around the point (`cx`, `cy`).
fn diamond(cv: &mut Canvas, cx: i32, cy: i32, hw: f32, hh: f32, c: Px) {
    for py in cy - hh.ceil() as i32..=cy + hh.ceil() as i32 {
        for px in cx - hw.ceil() as i32..=cx + hw.ceil() as i32 {
            let (dx, dy) = (
                (px as f32 + 0.5 - cx as f32).abs(),
                (py as f32 + 0.5 - cy as f32).abs(),
            );
            if dx / hw + dy / hh <= 1.0 {
                cv.set(px, py, c);
            }
        }
    }
}

/// Floor of `ISO_N` x `ISO_N` tiles whose back corner is at (`ox`, `oy`), plus the two back walls.
fn iso_shell(cv: &mut Canvas, ox: i32, oy: i32) {
    const BG: Px = [22, 24, 34];
    const WALL_L: Px = [58, 66, 94];
    const WALL_R: Px = [74, 84, 116];
    const WALL_TOP: Px = [96, 108, 146];
    const FLOOR_A: Px = [96, 102, 120];
    const FLOOR_B: Px = [86, 92, 110];
    const H: i32 = 7;
    for px in 0..cv.w as i32 {
        for py in 0..cv.h as i32 {
            cv.set(px, py, BG);
        }
    }
    // floor: invert the projection per pixel
    for py in 0..cv.h as i32 {
        for px in 0..cv.w as i32 {
            let (u, v) = (
                (px as f32 + 0.5 - ox as f32) / 4.0,
                (py as f32 + 0.5 - oy as f32) / 2.0,
            );
            let (gx, gy) = ((u + v) / 2.0, (v - u) / 2.0);
            if (0.0..ISO_N as f32).contains(&gx) && (0.0..ISO_N as f32).contains(&gy) {
                cv.set(
                    px,
                    py,
                    if (gx as i32 + gy as i32) % 2 == 0 {
                        FLOOR_A
                    } else {
                        FLOOR_B
                    },
                );
            }
        }
    }
    // walls rise from the two back edges of the floor
    for i in 0..4 * ISO_N {
        let base = oy + i / 2;
        for (x, c) in [(ox + i, WALL_R), (ox - 1 - i, WALL_L)] {
            for y in base - H..base {
                cv.set(x, y, c);
            }
            cv.set(x, base - H, WALL_TOP);
        }
    }
    // a window on each wall
    for i in 3..8 {
        for (x, c) in [(ox + i, [140, 190, 245]), (ox - 1 - i, [120, 170, 230])] {
            let base = oy + i / 2;
            cv.rect(x, base - 6, 1, 3, c);
        }
    }
}

/// One iso workstation centered on the floor point (`cx`, `cy`): worker, desk, monitor and the state's animation.
fn iso_desk(
    cv: &mut Canvas,
    cx: i32,
    cy: i32,
    (state, f, selected): (AgentState, usize, bool),
    shirt: Px,
    accent: Px,
) {
    let f = f as i32;
    let floor = [91, 97, 115];
    // the tile under the desk takes the account's shirt color; the selected one lights up
    diamond(
        cv,
        cx,
        cy,
        4.0,
        2.0,
        mix_px(if selected { accent } else { shirt }, floor, 0.5),
    );

    // worker, behind the desk
    let down = i32::from(state == AgentState::Idle);
    let hy = cy - 11 + down;
    cv.rect(cx - 4, hy, 3, 1, HAIR);
    cv.rect(cx - 4, hy + 1, 3, 2, SKIN);
    cv.rect(cx - 4, cy - 8, 3, 3, shirt);
    match state {
        AgentState::Idle => {
            cv.set(cx - 3, hy + 1, SKIN_SHADE);
            cv.set(cx - 5 + f % 2, cy - 14 - f / 2, WHITE);
        }
        AgentState::Working => {
            cv.set(cx - 3, hy + 1, HAIR);
            cv.set(cx - 1 + f % 2, cy - 6, SKIN);
        }
        AgentState::Attention => {
            cv.set(cx - 3, hy + 1, HAIR);
            cv.rect(cx - 5, cy - 11 + f % 2, 1, 3, SKIN);
            cv.rect(cx - 6, cy - 14, 1, 2, AMBER);
        }
        AgentState::Completed => {
            cv.set(cx - 3, hy + 1, HAIR);
            cv.rect(cx - 5, cy - 12, 1, 3, SKIN);
            cv.rect(cx - 1, cy - 12, 1, 3, SKIN);
            for i in 0..5 {
                cv.set(
                    cx - 6 + (i * 3) % 12,
                    cy - 15 + (i * 2 + f * 2) % 9,
                    CONFETTI[i as usize % CONFETTI.len()],
                );
            }
        }
    }

    // desk: top slab and two faces
    let top = cy - 3;
    for px in cx - 3..cx + 3 {
        let mut bottom = None;
        for py in top - 2..top + 2 {
            let (dx, dy) = (
                (px as f32 + 0.5 - cx as f32).abs(),
                (py as f32 + 0.5 - top as f32).abs(),
            );
            if dx / 3.5 + dy / 2.5 <= 1.0 {
                bottom = Some(py);
            }
        }
        if let Some(b) = bottom {
            cv.rect(
                px,
                b + 1,
                1,
                3,
                if px < cx { DESK_FRONT } else { DESK_DARK },
            );
        }
    }
    diamond(cv, cx, top, 3.5, 2.5, DESK_TOP);

    // monitor on the desk, its screen shows the state
    cv.rect(cx, cy - 10, 4, 4, BEZEL);
    cv.set(cx + 1, cy - 6, BEZEL);
    let screen = |cv: &mut Canvas, c: Px| cv.rect(cx + 1, cy - 9, 2, 2, c);
    match state {
        AgentState::Working => {
            screen(cv, [18, 26, 38]);
            for (i, c) in [(0, GREEN), (1, [96, 165, 250])] {
                if (i + f) % 4 != 3 {
                    cv.set(cx + 1 + i, cy - 9 + (i + f) % 2, c);
                }
            }
        }
        AgentState::Idle => screen(cv, [20, 24, 36]),
        AgentState::Attention => screen(
            cv,
            if f % 2 == 0 {
                [170, 50, 56]
            } else {
                [214, 150, 30]
            },
        ),
        AgentState::Completed => {
            screen(cv, [28, 120, 80]);
            cv.set(cx + 1, cy - 8, WHITE);
        }
    }
}

/// The isometric room: both accounts, one desk each, side by side on the floor's diagonal.
fn iso_scene(
    cols: usize,
    agents: &[(&str, AgentState, bool, usize)],
    ms: u64,
    accent: Px,
) -> Canvas {
    let mut cv = Canvas::new(cols, ISO_ROWS * 2, [0, 0, 0]);
    let (ox, oy) = (cols as i32 / 2, 7);
    iso_shell(&mut cv, ox, oy);
    // the first desk at the left end of the diagonal gx + gy = ISO_N - 1; one desk sits in the middle
    let spots: &[(i32, i32)] = match agents.len() {
        1 => &[(1, 1)],
        2 => &[(0, 2), (2, 0)],
        _ => &[(0, 2), (1, 1), (2, 0)],
    };
    for (&(gx, gy), &(profile, state, selected, subs)) in spots.iter().zip(agents) {
        let (cx, cy) = (ox + (gx - gy) * 4, oy + (gx + gy + 1) * 2);
        iso_desk(
            &mut cv,
            cx,
            cy,
            (state, frame_index(state, ms, 4), selected),
            look(profile).shirt,
            accent,
        );
        drones(&mut cv, cx - 7, cy + 3, subs, ms);
    }
    cv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canvas_prints_two_pixel_rows_per_text_row() {
        let mut cv = Canvas::new(2, 4, [0, 0, 0]);
        cv.set(0, 0, [255, 0, 0]);
        cv.set(0, 1, [0, 255, 0]);
        let l = cv.lines();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].spans[0].style.fg, Some(Color::Rgb(255, 0, 0)));
        assert_eq!(l[0].spans[0].style.bg, Some(Color::Rgb(0, 255, 0)));
    }

    #[test]
    fn every_state_and_room_draws_inside_the_canvas_and_the_frames_differ() {
        for profile in ["EMPRESA", "PESSOAL"] {
            for st in [
                AgentState::Idle,
                AgentState::Working,
                AgentState::Attention,
                AgentState::Completed,
            ] {
                let a = scene(profile, 40, 9, &[(st, true), (st, false)], 0, GREEN);
                let b = scene(
                    profile,
                    40,
                    9,
                    &[(st, true), (st, false)],
                    super::super::frame_ms(st),
                    GREEN,
                );
                assert_eq!((a.w, a.h), (40, 18));
                assert_ne!(a.px, b.px, "{profile} {st:?} should animate");
            }
        }
    }

    #[test]
    fn subagents_add_drones_over_the_worker_only_when_there_are_any() {
        let base = scene("EMPRESA", 32, 9, &[(AgentState::Working, false)], 0, GREEN);
        let mut with = scene("EMPRESA", 32, 9, &[(AgentState::Working, false)], 0, GREEN);
        let none = with.px.clone();
        let dt = with.h as i32 - 6;
        drones(&mut with, slot_xs(32, 1)[0], dt, 0, 0);
        assert_eq!(with.px, none, "no subagents, no drones");
        drones(&mut with, slot_xs(32, 1)[0], dt, 5, 0);
        assert_ne!(with.px, base.px);
        // never more than three drones: five and three draw the same
        let mut three = base;
        drones(&mut three, slot_xs(32, 1)[0], dt, 3, 0);
        assert_eq!(with.px, three.px);
    }

    #[test]
    fn the_isometric_room_draws_one_to_three_desks_and_animates() {
        for n in 1..=3 {
            let ags: Vec<(&str, AgentState, bool, usize)> = (0..n)
                .map(|i| {
                    (
                        if i % 2 == 0 { "EMPRESA" } else { "PESSOAL" },
                        AgentState::Working,
                        i == 0,
                        0,
                    )
                })
                .collect();
            let a = iso_scene(44, &ags, 0, GREEN);
            let b = iso_scene(44, &ags, super::super::frame_ms(AgentState::Working), GREEN);
            assert_eq!((a.w, a.h), (44, ISO_ROWS * 2));
            assert_ne!(a.px, b.px, "{n} desks should animate");
        }
    }

    #[test]
    fn the_rooms_look_different() {
        let a = scene("EMPRESA", 32, 6, &[(AgentState::Idle, false)], 0, GREEN);
        let b = scene("PESSOAL", 32, 6, &[(AgentState::Idle, false)], 0, GREEN);
        assert_ne!(a.px, b.px);
    }

    #[test]
    #[ignore]
    fn dump_iso() {
        let Ok(dir) = std::env::var("ROOM_DUMP") else {
            return;
        };
        for (i, st) in [
            AgentState::Idle,
            AgentState::Working,
            AgentState::Attention,
            AgentState::Completed,
        ]
        .into_iter()
        .enumerate()
        {
            for fr in 0..2u64 {
                let ags = [
                    ("EMPRESA", st, true, 2),
                    ("PESSOAL", AgentState::Working, false, 0),
                    ("EMPRESA", AgentState::Idle, false, 0),
                ];
                let cv = iso_scene(44, &ags, fr * 350, GREEN);
                let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
                out.extend(cv.px.iter().flatten());
                std::fs::write(format!("{dir}/iso{i}{fr}.ppm"), out).unwrap();
            }
        }
    }

    /// `ROOM_DUMP=/path/dir cargo test dump_room -- --ignored` writes PPMs to look at the art.
    #[test]
    #[ignore]
    fn dump_room() {
        let Ok(dir) = std::env::var("ROOM_DUMP") else {
            return;
        };
        for (i, st) in [
            AgentState::Idle,
            AgentState::Working,
            AgentState::Attention,
            AgentState::Completed,
        ]
        .into_iter()
        .enumerate()
        {
            for (j, profile) in ["EMPRESA", "PESSOAL"].into_iter().enumerate() {
                for fr in 0..4u64 {
                    let ms = fr
                        * match st {
                            AgentState::Working => 180,
                            AgentState::Idle => 650,
                            _ => 350,
                        };
                    let cv = scene(
                        profile,
                        36,
                        9,
                        &[(st, true), (AgentState::Working, false)],
                        ms,
                        GREEN,
                    );
                    let mut out = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
                    out.extend(cv.px.iter().flatten());
                    std::fs::write(format!("{dir}/r{i}{j}{fr}.ppm"), out).unwrap();
                }
            }
        }
    }
}
