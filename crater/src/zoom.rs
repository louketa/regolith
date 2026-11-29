//! Zoom between a tab and an embedded program: a rounded window grows from the middle of the screen until
//! it fills it (going out, it shrinks back), with the other frame sampled down inside it.

use ratatui::buffer::Buffer;
use ratatui::style::Color;
use ratatui::text::Span;
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(280);
/// The window starts at this fraction of the screen, and never below `MIN_W` x `MIN_H` cells.
const START: f32 = 0.12;
const MIN_W: usize = 6;
const MIN_H: usize = 3;

pub struct Zoom {
    from: Buffer,
    /// Zooming out of a program (its frame shrinks away) instead of into one.
    out: bool,
    accent: Color,
    started: Instant,
}

impl Zoom {
    pub fn new(from: Buffer, out: bool, accent: Color) -> Self {
        Zoom {
            from,
            out,
            accent,
            started: Instant::now(),
        }
    }

    #[cfg(test)]
    pub fn is_out(&self) -> bool {
        self.out
    }

    pub fn done(&self) -> bool {
        self.started.elapsed() >= DURATION
    }

    /// Replaces everything under the tab strip in `to` (the finished new frame) with the in-between frame.
    pub fn apply(&self, to: &mut Buffer) {
        if self.from.area != to.area {
            return;
        }
        let t = (self.started.elapsed().as_secs_f32() / DURATION.as_secs_f32()).min(1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        blend(&self.from, to, self.out, ease, self.accent);
    }
}

/// `ease` in 0..=1 is how far the animation went. Going in, a window of the new frame grows over the old one;
/// going out, the old frame shrinks over the new one. Row 0 (the tab strip) is left as `to` has it.
fn blend(from: &Buffer, to: &mut Buffer, out: bool, ease: f32, accent: Color) {
    let area = to.area;
    let (w, h) = (
        area.width as usize,
        (area.height as usize).saturating_sub(1),
    );
    if w == 0 || h == 0 {
        return;
    }
    let frac = START + (1.0 - START) * if out { 1.0 - ease } else { ease };
    let rw = ((w as f32 * frac).round() as usize).clamp(MIN_W.min(w), w);
    let rh = ((h as f32 * frac).round() as usize).clamp(MIN_H.min(h), h);
    let (rx, ry) = ((w - rw) / 2, (h - rh) / 2);
    let full = rw == w && rh == h;

    let new = to.clone();
    let (inner, outer) = if out { (from, &new) } else { (&new, from) };
    let cell_at =
        |b: &Buffer, x: usize, y: usize| b[(area.x + x as u16, area.y + 1 + y as u16)].clone();
    for y in 0..h {
        for x in 0..w {
            let in_window = (rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y);
            let cell = if !in_window {
                cell_at(outer, x, y)
            } else if full {
                cell_at(inner, x, y)
            } else {
                let sx = (((x - rx) as f32 + 0.5) / rw as f32 * w as f32) as usize;
                let sy = (((y - ry) as f32 + 0.5) / rh as f32 * h as f32) as usize;
                let mut c = cell_at(inner, sx.min(w - 1), sy.min(h - 1));
                // a wide glyph (or its empty continuation cell) sampled on its own would break the row
                if c.symbol().is_empty() || Span::raw(c.symbol().to_string()).width() > 1 {
                    c.set_symbol(" ");
                }
                c
            };
            to[(area.x + x as u16, area.y + 1 + y as u16)] = cell;
        }
    }
    if full {
        return;
    }
    let mut put = |x: usize, y: usize, s: &str| {
        let c = &mut to[(area.x + x as u16, area.y + 1 + y as u16)];
        c.reset();
        c.set_symbol(s).set_fg(accent);
    };
    let (x1, y1) = (rx + rw - 1, ry + rh - 1);
    for x in rx + 1..x1 {
        put(x, ry, "─");
        put(x, y1, "─");
    }
    for y in ry + 1..y1 {
        put(rx, y, "│");
        put(x1, y, "│");
    }
    put(rx, ry, "╭");
    put(x1, ry, "╮");
    put(rx, y1, "╰");
    put(x1, y1, "╯");
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn filled(ch: &str) -> Buffer {
        let mut b = Buffer::empty(Rect::new(0, 0, 40, 12));
        for y in 0..12 {
            for x in 0..40 {
                b[(x, y)].set_symbol(ch);
            }
        }
        b
    }

    fn at(b: &Buffer, x: u16, y: u16) -> String {
        b[(x, y)].symbol().to_string()
    }

    /// Body cells (below the tab strip) that differ from `bg`.
    fn inside(b: &Buffer, bg: &str) -> Vec<(u16, u16)> {
        (1..12)
            .flat_map(|y| (0..40).map(move |x| (x, y)))
            .filter(|&(x, y)| at(b, x, y) != bg)
            .collect()
    }

    const RED: Color = Color::Red;

    #[test]
    fn zoom_in_opens_a_small_window_of_the_new_frame_over_the_old_one() {
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, false, 0.0, RED);
        assert_eq!(
            (at(&to, 0, 1).as_str(), at(&to, 39, 11).as_str()),
            ("a", "a"),
            "outside the window the old frame stays"
        );
        assert_eq!(
            at(&to, 20, 6),
            "b",
            "the new frame shows through the middle"
        );
        assert!(
            (0..40).all(|x| at(&to, x, 0) == "b"),
            "the tab strip is always the new one"
        );
    }

    #[test]
    fn zoom_in_ends_on_the_new_frame() {
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, false, 1.0, RED);
        assert!(inside(&to, "b").is_empty());
    }

    #[test]
    fn zoom_out_starts_on_the_old_frame_and_ends_with_it_small_in_the_middle() {
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, true, 0.0, RED);
        assert!(inside(&to, "a").is_empty(), "starts full of the old frame");
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, true, 1.0, RED);
        assert_eq!(
            (at(&to, 0, 1).as_str(), at(&to, 39, 11).as_str()),
            ("b", "b")
        );
        assert_eq!(at(&to, 20, 6), "a");
    }

    #[test]
    fn the_window_only_grows_and_stays_centered() {
        let mut last = 0;
        for ease in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let (from, mut to) = (filled("a"), filled("b"));
            blend(&from, &mut to, false, ease, RED);
            let cells = inside(&to, "a");
            assert!(cells.len() >= last, "ease {ease}: {} < {last}", cells.len());
            last = cells.len();
            if ease == 0.5 {
                let (x0, x1) = (
                    cells.iter().map(|c| c.0).min().unwrap(),
                    cells.iter().map(|c| c.0).max().unwrap(),
                );
                let (y0, y1) = (
                    cells.iter().map(|c| c.1).min().unwrap(),
                    cells.iter().map(|c| c.1).max().unwrap(),
                );
                assert!(
                    (x0 as i32 - (39 - x1) as i32).abs() <= 1,
                    "horizontally centered: {x0}..{x1}"
                );
                assert!(
                    (y0 as i32 - 1 - (11 - y1) as i32).abs() <= 1,
                    "vertically centered: {y0}..{y1}"
                );
            }
        }
    }

    #[test]
    fn the_window_has_a_rounded_border_in_the_accent_color() {
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, false, 0.5, RED);
        let cells = inside(&to, "a");
        let (x0, x1) = (
            cells.iter().map(|c| c.0).min().unwrap(),
            cells.iter().map(|c| c.0).max().unwrap(),
        );
        let (y0, y1) = (
            cells.iter().map(|c| c.1).min().unwrap(),
            cells.iter().map(|c| c.1).max().unwrap(),
        );
        assert_eq!(
            (at(&to, x0, y0).as_str(), at(&to, x1, y0).as_str()),
            ("╭", "╮")
        );
        assert_eq!(
            (at(&to, x0, y1).as_str(), at(&to, x1, y1).as_str()),
            ("╰", "╯")
        );
        assert_eq!(to[(x0, y0)].style().fg, Some(RED));
    }

    #[test]
    fn wide_symbols_are_not_carried_into_a_scaled_window() {
        let (from, mut to) = (filled("a"), filled("⚡"));
        blend(&from, &mut to, false, 0.5, RED);
        assert!(inside(&to, "a").iter().all(|&(x, y)| at(&to, x, y) != "⚡"));
    }

    #[test]
    fn frames_of_different_sizes_are_left_alone() {
        let z = Zoom::new(Buffer::empty(Rect::new(0, 0, 10, 4)), false, RED);
        let mut to = filled("b");
        z.apply(&mut to);
        assert!(inside(&to, "b").is_empty());
    }
}
