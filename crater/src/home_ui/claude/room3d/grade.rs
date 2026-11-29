//! A colour filter over the finished picture, so the room sits in the palette of the active theme. Every pixel is
//! pulled toward a ramp made of the theme's colours (shadows into its deep tone, mid-tones through the two accents,
//! highlights into its text colour) and mixed with the original. The ramp keeps each pixel's own brightness, so only
//! the hue moves: writing and shapes stay as readable as before. It is a 256-entry table, so it costs one lookup per
//! pixel and works on any band of the picture on its own.

use super::Px;

/// The theme colours the filter is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Palette {
    pub deep: Px,
    pub accent: Px,
    pub accent2: Px,
    pub light: Px,
}

/// How much of the ramp is mixed in (out of 256) for a grey pixel, and for the most colourful ones: the filter works
/// on the neutrals (walls, floor, whites) and leaves skin, shirts, wood and the state colours mostly alone.
const NEUTRAL: u32 = 140;
const COLOURFUL: u32 = 24;

fn luma(p: Px) -> u32 {
    (54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2])) >> 8
}

fn lerp(a: Px, b: Px, t: f32) -> [f32; 3] {
    [0, 1, 2].map(|c| f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * t)
}

pub(super) struct Grade {
    lut: [Px; 256],
}

impl Grade {
    pub(super) fn new(p: &Palette) -> Self {
        let mut lut = [[0u8; 3]; 256];
        for (l, out) in lut.iter_mut().enumerate() {
            let t = l as f32 / 255.0;
            // shadows -> deep, then accent2, then accent, highlights -> the theme's light colour
            let c = if t < 0.30 {
                lerp(p.deep, p.accent2, t / 0.30 * 0.6)
            } else if t < 0.62 {
                lerp(p.accent2, p.accent, (t - 0.30) / 0.32)
            } else {
                lerp(p.accent, p.light, (t - 0.62) / 0.38)
            };
            // keep the brightness of the pixel that is being filtered: only its hue changes
            let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let k = if y > 1.0 { l as f32 / y } else { 1.0 };
            *out = c.map(|v| (v * k).clamp(0.0, 255.0) as u8);
        }
        Self { lut }
    }

    /// Filters `px` in place.
    pub(super) fn apply(&self, px: &mut [Px]) {
        for p in px {
            let ramp = self.lut[luma(*p) as usize];
            let (hi, lo) = (
                u32::from(p[0].max(p[1]).max(p[2])),
                u32::from(p[0].min(p[1]).min(p[2])),
            );
            // saturation 0..256: the more colourful the pixel, the less of the ramp it takes (quadratically)
            let sat = ((hi - lo) * 256).checked_div(hi).unwrap_or(0);
            let calm = 256 - sat;
            let k = ((NEUTRAL * calm * calm) >> 16) + COLOURFUL;
            for c in 0..3 {
                p[c] = ((u32::from(p[c]) * (256 - k) + u32::from(ramp[c]) * k) >> 8) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAL: Palette = Palette {
        deep: [20, 12, 40],
        accent: [0, 240, 255],
        accent2: [255, 42, 160],
        light: [224, 240, 255],
    };

    #[test]
    fn the_filter_keeps_the_brightness_of_each_pixel() {
        let g = Grade::new(&PAL);
        for base in [[52, 60, 84], [200, 140, 80], [30, 150, 90], [240, 244, 250]] {
            let mut px = [base];
            g.apply(&mut px);
            let (a, b) = (luma(base) as i32, luma(px[0]) as i32);
            assert!((a - b).abs() <= 6, "{base:?} -> {:?}", px[0]);
        }
    }

    #[test]
    fn it_moves_the_hue_toward_the_theme_and_a_different_theme_moves_it_elsewhere() {
        let wall = [52, 60, 84];
        let (mut a, mut b) = ([wall], [wall]);
        Grade::new(&PAL).apply(&mut a);
        Grade::new(&Palette {
            deep: [10, 20, 14],
            accent: [61, 214, 140],
            accent2: [96, 165, 250],
            light: [231, 234, 240],
        })
        .apply(&mut b);
        assert_ne!(a[0], wall);
        assert_ne!(a[0], b[0]);
        // the magenta of the first theme's shadows pulls the red channel of a bluish wall up
        assert!(a[0][0] > wall[0]);
    }

    #[test]
    fn it_only_mixes_in_part_of_the_ramp_so_the_scene_stays_itself() {
        let orange = [240, 140, 40];
        let mut px = [orange];
        Grade::new(&PAL).apply(&mut px);
        // still clearly the same warm colour: red stays the strongest channel
        assert!(px[0][0] > px[0][1] && px[0][0] > px[0][2], "{:?}", px[0]);
    }

    #[test]
    fn black_and_white_stay_in_range() {
        let g = Grade::new(&PAL);
        let mut px = [[0, 0, 0], [255, 255, 255]];
        g.apply(&mut px);
        assert!(px[0].iter().all(|v| *v < 30));
        assert!(px[1].iter().all(|v| *v > 200));
    }
}
