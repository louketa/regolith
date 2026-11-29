//! Horizontal slide between tabs: the old frame leaves, the new one enters, the tab strip stays put.

use ratatui::buffer::Buffer;
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(240);

pub struct Slide {
    from: Buffer,
    /// New tab sits to the right of the old one (the content moves left).
    forward: bool,
    started: Instant,
}

impl Slide {
    pub fn new(from: Buffer, forward: bool) -> Self {
        Slide {
            from,
            forward,
            started: Instant::now(),
        }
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
        blend(&self.from, to, self.forward, ease);
    }
}

/// `ease` in 0..=1: 0 shows only `from`, 1 only `to`. Row 0 (the tab strip) is left as `to` has it.
fn blend(from: &Buffer, to: &mut Buffer, forward: bool, ease: f32) {
    let area = to.area;
    let w = area.width as usize;
    let (left, right, offset) = if forward {
        (from, &to.clone(), ease)
    } else {
        (&to.clone(), from, 1.0 - ease)
    };
    let offset = (w as f32 * offset).round() as usize;
    for y in area.y + 1..area.y + area.height {
        for x in 0..w {
            let strip_x = x + offset;
            let (src, sx) = if strip_x < w {
                (left, strip_x)
            } else {
                (right, strip_x - w)
            };
            let cell = src[(area.x + sx as u16, y)].clone();
            to[(area.x + x as u16, y)] = cell;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn filled(ch: &str) -> Buffer {
        let mut b = Buffer::empty(Rect::new(0, 0, 10, 3));
        for y in 0..3 {
            for x in 0..10 {
                b[(x, y)].set_symbol(ch);
            }
        }
        b
    }

    fn row(b: &Buffer, y: u16) -> String {
        (0..10).map(|x| b[(x, y)].symbol().to_string()).collect()
    }

    #[test]
    fn forward_pushes_the_old_frame_out_to_the_left_and_keeps_the_strip() {
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, true, 0.3);
        assert_eq!(row(&to, 0), "bbbbbbbbbb");
        assert_eq!(row(&to, 1), "aaaaaaabbb");
    }

    #[test]
    fn backward_pulls_the_new_frame_in_from_the_left() {
        let (from, mut to) = (filled("a"), filled("b"));
        blend(&from, &mut to, false, 0.3);
        assert_eq!(row(&to, 1), "bbbaaaaaaa");
    }

    #[test]
    fn ends_on_the_new_frame_and_starts_on_the_old_one() {
        for forward in [true, false] {
            let (from, mut to) = (filled("a"), filled("b"));
            blend(&from, &mut to, forward, 1.0);
            assert_eq!(row(&to, 2), "bbbbbbbbbb");
            let (from, mut to) = (filled("a"), filled("b"));
            blend(&from, &mut to, forward, 0.0);
            assert_eq!(row(&to, 2), "aaaaaaaaaa");
        }
    }
}
