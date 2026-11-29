//! Picks the animation for a tab switch: zoom when going into (or out of) a third-party program running in
//! a session tab, slide between everything else.

use crate::app::Tab;
use crate::slide::Slide;
use crate::zoom::Zoom;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

pub enum Transition {
    Slide(Slide),
    Zoom(Zoom),
}

impl Transition {
    /// `frame` is what was on screen before the switch.
    pub fn between(tabs: &[Tab], from: Tab, to: Tab, frame: Buffer, accent: Color) -> Transition {
        match (
            matches!(from, Tab::Session(_)),
            matches!(to, Tab::Session(_)),
        ) {
            (false, true) => Transition::zoom_in(frame, accent),
            (true, false) => Transition::Zoom(Zoom::new(frame, true, accent)),
            _ => Transition::Slide(Slide::new(frame, slides_forward(tabs, from, to))),
        }
    }

    /// A window of the new frame grows over `frame` (e.g. the "opening…" card giving way to the program).
    pub fn zoom_in(frame: Buffer, accent: Color) -> Transition {
        Transition::Zoom(Zoom::new(frame, false, accent))
    }

    /// The hub opening: the first screen grows out of a blank one, the same zoom as entering a tool.
    pub fn opening(area: Rect, accent: Color) -> Transition {
        Transition::zoom_in(Buffer::empty(area), accent)
    }

    pub fn done(&self) -> bool {
        match self {
            Transition::Slide(s) => s.done(),
            Transition::Zoom(z) => z.done(),
        }
    }

    pub fn apply(&self, to: &mut Buffer) {
        match self {
            Transition::Slide(s) => s.apply(to),
            Transition::Zoom(z) => z.apply(to),
        }
    }
}

/// Which way a switch slides. A tab no longer in the strip (its program ended and closed it) counts as
/// the far right, so leaving it slides back like any other close.
pub fn slides_forward(tabs: &[Tab], from: Tab, to: Tab) -> bool {
    let pos = |t: Tab| tabs.iter().position(|x| *x == t).unwrap_or(usize::MAX);
    pos(to) >= pos(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Cell;
    use ratatui::layout::Rect;
    use ratatui::style::Color;

    fn kind(t: &Transition) -> &'static str {
        match t {
            Transition::Slide(_) => "slide",
            Transition::Zoom(z) if z.is_out() => "zoom-out",
            Transition::Zoom(_) => "zoom-in",
        }
    }

    fn pick(tabs: &[Tab], from: Tab, to: Tab) -> &'static str {
        kind(&Transition::between(
            tabs,
            from,
            to,
            Buffer::empty(Rect::new(0, 0, 10, 4)),
            Color::Red,
        ))
    }

    #[test]
    fn the_opening_zooms_in_from_a_blank_screen() {
        let area = Rect::new(0, 0, 40, 12);
        let t = Transition::opening(area, Color::Red);
        assert_eq!(kind(&t), "zoom-in");
        assert!(!t.done());
        let mut to = Buffer::filled(area, Cell::new("x"));
        t.apply(&mut to);
        // the window has only just started to grow: the corner still shows the blank screen, the tab strip stays
        assert_eq!(to[(0, 1)].symbol(), " ");
        assert_eq!(to[(0, 0)].symbol(), "x");
    }

    #[test]
    fn entering_or_leaving_a_third_party_session_zooms_and_other_switches_slide() {
        let tabs = [Tab::Systems, Tab::Smith, Tab::Session(0), Tab::Session(1)];
        assert_eq!(pick(&tabs, Tab::Systems, Tab::Session(0)), "zoom-in");
        assert_eq!(pick(&tabs, Tab::Smith, Tab::Session(1)), "zoom-in");
        assert_eq!(pick(&tabs, Tab::Session(0), Tab::Systems), "zoom-out");
        assert_eq!(pick(&tabs, Tab::Systems, Tab::Smith), "slide");
        assert_eq!(
            pick(&tabs, Tab::Session(0), Tab::Session(1)),
            "slide",
            "between two sessions there is no 'outside' to zoom from"
        );
    }

    #[test]
    fn slide_direction_follows_the_strip_and_a_closed_tab_counts_as_to_the_right() {
        let tabs = [Tab::Systems, Tab::Smith, Tab::Session(0)];
        assert!(slides_forward(&tabs, Tab::Systems, Tab::Smith));
        assert!(!slides_forward(&tabs, Tab::Smith, Tab::Systems));
        // the tab was closed (its program ended): it is no longer in the strip, and we still go back
        assert!(!slides_forward(
            &[Tab::Systems, Tab::Smith],
            Tab::Session(0),
            Tab::Systems
        ));
    }
}
