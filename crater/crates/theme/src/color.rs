//! Color helpers with the exact numeric behavior of the Python engine.

/// `#rrggbb` -> `r;g;b` (decimal), as used by SGR sequences.
pub fn hex_rgb(h: &str) -> String {
    let (r, g, b) = rgb(h);
    format!("{r};{g};{b}")
}

pub fn rgb(h: &str) -> (u8, u8, u8) {
    let h = h.trim_start_matches('#');
    let part = |i: usize| {
        h.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .unwrap_or(0)
    };
    (part(0), part(2), part(4))
}

/// Python's `round`: halves go to the even neighbor (banker's rounding).
pub fn py_round(x: f64) -> i64 {
    let floor = x.floor();
    let diff = x - floor;
    let rounded = if diff < 0.5 {
        floor
    } else if diff > 0.5 {
        floor + 1.0
    } else if floor % 2.0 == 0.0 {
        floor
    } else {
        floor + 1.0
    };
    rounded as i64
}

/// Mixes `a` with `b` (t=0 -> a, t=1 -> b).
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let (ra, rb) = (rgb(a), rgb(b));
    let ch = |x: u8, y: u8| py_round(x as f64 + (y as f64 - x as f64) * t);
    format!(
        "#{:02x}{:02x}{:02x}",
        ch(ra.0, rb.0),
        ch(ra.1, rb.1),
        ch(ra.2, rb.2)
    )
}

/// Python's `colorsys.rgb_to_hsv` (inputs and outputs in 0..1).
pub fn rgb_to_hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let range = maxc - minc;
    if minc == maxc {
        return (0.0, 0.0, maxc);
    }
    let s = range / maxc;
    let (rc, gc, bc) = ((maxc - r) / range, (maxc - g) / range, (maxc - b) / range);
    let h = if r == maxc {
        bc - gc
    } else if g == maxc {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    ((h / 6.0).rem_euclid(1.0), s, maxc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_to_decimal_triplet() {
        assert_eq!(hex_rgb("#ff79c6"), "255;121;198");
        assert_eq!(hex_rgb("282a36"), "40;42;54");
    }

    #[test]
    fn round_matches_python_bankers_rounding() {
        assert_eq!(
            [
                py_round(0.5),
                py_round(1.5),
                py_round(2.5),
                py_round(-0.5),
                py_round(2.4),
                py_round(2.6)
            ],
            [0, 2, 2, 0, 2, 3]
        );
    }

    #[test]
    fn mix_endpoints_and_midpoint() {
        assert_eq!(mix("#000000", "#ffffff", 0.0), "#000000");
        assert_eq!(mix("#000000", "#ffffff", 1.0), "#ffffff");
        assert_eq!(mix("#000000", "#ffffff", 0.5), "#808080"); // 127.5 -> 128 (even)
        assert_eq!(mix("#010101", "#ffffff", 0.5), "#808080"); // 128.0
    }

    #[test]
    fn hsv_matches_colorsys() {
        let (h, s, v) = rgb_to_hsv(1.0, 0.0, 0.0);
        assert_eq!((h, s, v), (0.0, 1.0, 1.0));
        let (h, _, _) = rgb_to_hsv(0.0, 0.0, 1.0);
        assert!((h - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!(rgb_to_hsv(0.5, 0.5, 0.5), (0.0, 0.0, 0.5));
    }
}
