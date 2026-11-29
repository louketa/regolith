//! The 3D office: every session of both accounts in one room, drawn by a tiny software rasterizer (flat-shaded
//! polygons, z-buffer, perspective camera that slowly orbits the room, like a 1995 game). No GPU, no browser: the image
//! is rendered at 2x3 sub-pixels per text cell and printed with sextant glyphs.

mod grade;
mod voxel;

use super::room::{Px, doing, look, rgb_of};
use super::{frame_index, now_ms, profile_badge, sextant_cell, spread, state_chip};
use crate::home_src::claude::{AgentState, Claude};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

/// Smallest card that gets the 3D room (columns, rows).
pub(super) const MIN_W: u16 = 60;
pub(super) const MIN_H: u16 = 10;
/// Most desks in the room.
const MAX_DESKS: usize = 5;
/// Width of the space of one desk, in room units.
const SLOT: f32 = 3.0;
/// Sub-pixels per text cell (wide, tall) in the sextant version, and per column in the real-pixel version (the row is
/// twice that).
const SEXT: (usize, usize) = (2, 3);
const IMG: usize = 8;
/// Supersampling of the real-pixel picture: it is drawn this many times wider and taller and averaged down.
const SUPER: usize = 2;
/// Above this many picture pixels (a huge terminal) the supersampling is off: the pixels are dense enough anyway.
const SUPER_MAX_PX: usize = 3_200_000;

const SKINS: [Px; 4] = [
    [240, 190, 150],
    [222, 168, 128],
    [176, 124, 90],
    [124, 84, 58],
];
const HAIRS: [Px; 5] = [
    [45, 36, 40],
    [96, 62, 40],
    [190, 150, 80],
    [150, 60, 40],
    [90, 90, 98],
];
const WOOD: Px = [196, 146, 92];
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

#[derive(Clone, Copy)]
struct V(f32, f32, f32);

impl V {
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    fn dot(self, o: V) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    fn cross(self, o: V) -> V {
        V(
            self.1 * o.2 - self.2 * o.1,
            self.2 * o.0 - self.0 * o.2,
            self.0 * o.1 - self.1 * o.0,
        )
    }
    fn norm(self) -> V {
        let l = self.dot(self).sqrt().max(1e-6);
        V(self.0 / l, self.1 / l, self.2 / l)
    }
}

struct Cam {
    pos: V,
    right: V,
    up: V,
    fwd: V,
    focal: f32,
    /// Raster rows per room unit at distance 1 (the picture's pixels are square on the screen).
    vy: f32,
    w: f32,
    h: f32,
    /// Raster pixels per text column and per text row.
    sx: f32,
    sy: f32,
}

impl Cam {
    /// Raster position and depth of a world point (`None` behind the camera).
    fn project(&self, p: V) -> Option<(f32, f32, f32)> {
        let d = p.sub(self.pos);
        let z = d.dot(self.fwd);
        if z < 0.1 {
            return None;
        }
        Some((
            self.w / 2.0 + d.dot(self.right) / z * self.focal * self.sx,
            self.h / 2.0 - d.dot(self.up) / z * self.vy,
            z,
        ))
    }
}

struct Raster {
    w: usize,
    /// Rows held: a band of the picture, which starts at raster row `y0`.
    h: usize,
    y0: usize,
    px: Vec<Px>,
    z: Vec<f32>,
}

fn shade(c: Px, k: f32) -> Px {
    let m = |v: u8| (f32::from(v) * k).clamp(0.0, 255.0) as u8;
    [m(c[0]), m(c[1]), m(c[2])]
}

fn mix(a: Px, b: Px, t: f32) -> Px {
    let m = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

impl Raster {
    /// The rows `y0..y0 + h` of a picture `w` wide: everything is drawn with the coordinates of the whole picture and
    /// only these rows are kept, so bands can be drawn on different threads and put back together.
    fn band(w: usize, y0: usize, h: usize, bg: Px) -> Self {
        Self {
            w,
            h,
            y0,
            px: vec![bg; w * h],
            z: vec![0.0; w * h],
        }
    }

    /// Fills the triangle `a`, `b`, `c` (raster x, y and view depth). `color` gets the screen-space barycentric weights
    /// of the three corners and the interpolated 1/depth, and returns the pixel. Depth is kept as 1/z, which is linear
    /// on screen: pieces lying on the same plane agree with each other and decals do not bleed through.
    fn fill(
        &mut self,
        a: (f32, f32, f32),
        b: (f32, f32, f32),
        c: (f32, f32, f32),
        mut color: impl FnMut([f32; 3], f32) -> Px,
    ) {
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area.abs() < 1e-6 {
            return;
        }
        // the barycentric weights are linear in x and y: w = ax * x + ay * y + k
        let inv = 1.0 / area;
        let w0 = (
            (b.1 - c.1) * inv,
            (c.0 - b.0) * inv,
            (b.0 * c.1 - b.1 * c.0) * inv,
        );
        let w1 = (
            (c.1 - a.1) * inv,
            (a.0 - c.0) * inv,
            (c.0 * a.1 - c.1 * a.0) * inv,
        );
        let w2 = (-w0.0 - w1.0, -w0.1 - w1.1, 1.0 - w0.2 - w1.2);
        let ws = [w0, w1, w2];
        let ymin = (a.1.min(b.1).min(c.1).floor().max(self.y0 as f32)) as i32;
        let ymax = (a.1.max(b.1).max(c.1).ceil() as i32).min((self.y0 + self.h) as i32 - 1);
        let (xmin, xmax) = (
            a.0.min(b.0).min(c.0).floor().max(0.0),
            (a.0.max(b.0).max(c.0).ceil()).min(self.w as f32 - 1.0),
        );
        let (ia, ib, ic) = (1.0 / a.2, 1.0 / b.2, 1.0 / c.2);
        const EPS: f32 = 1e-4;
        for y in ymin..=ymax {
            let py = y as f32 + 0.5;
            // the pixels of this row inside the triangle: where all three weights are >= 0
            let (mut lo, mut hi) = (xmin, xmax);
            let mut empty = false;
            for &(ax, by, k) in &ws {
                let base = by * py + k + EPS;
                if ax > 1e-9 {
                    lo = lo.max((-base / ax - 0.5).ceil());
                } else if ax < -1e-9 {
                    hi = hi.min((-base / ax - 0.5).floor());
                } else if base < 0.0 {
                    empty = true;
                }
            }
            if empty || lo > hi {
                continue;
            }
            let row = (y as usize - self.y0) * self.w;
            let px0 = lo + 0.5;
            let mut w = ws.map(|(ax, by, k)| ax * px0 + by * py + k);
            for x in lo as usize..=hi as usize {
                let iz = w[0] * ia + w[1] * ib + w[2] * ic;
                let i = row + x;
                // the piece drawn last wins a tie: a decal on the same plane as what it sits on stays on top
                if iz >= self.z[i] * (1.0 - 2e-5) {
                    self.z[i] = iz.max(self.z[i]);
                    self.px[i] = color(w, iz);
                }
                for (wk, &(ax, _, _)) in w.iter_mut().zip(&ws) {
                    *wk += ax;
                }
            }
        }
    }

    fn tri(&mut self, a: (f32, f32, f32), b: (f32, f32, f32), c: (f32, f32, f32), col: Px) {
        self.fill(a, b, c, |_, _| col);
    }

    /// A triangle whose brightness runs from `k[0]` at `a` to `k[1]` at `b` and `k[2]` at `c` (voxel ambient occlusion).
    fn tri_lit(
        &mut self,
        a: (f32, f32, f32),
        b: (f32, f32, f32),
        c: (f32, f32, f32),
        col: Px,
        k: [f32; 3],
    ) {
        self.fill(a, b, c, |w, _| {
            shade(col, w[0] * k[0] + w[1] * k[1] + w[2] * k[2])
        });
    }

    /// A textured quad (corners top-left, top-right, bottom-right, bottom-left), perspective-correct and filtered.
    fn tex_quad(&mut self, cam: &Cam, p: [V; 4], tex: &Tex) {
        let q: Vec<_> = p.iter().filter_map(|&v| cam.project(v)).collect();
        if q.len() != 4 {
            return;
        }
        let uv = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        for t in [[0, 1, 2], [0, 2, 3]] {
            let iz = t.map(|i| 1.0 / q[i].2);
            self.fill(q[t[0]], q[t[1]], q[t[2]], |w, z| {
                let u = (0..3).map(|k| w[k] * iz[k] * uv[t[k]].0).sum::<f32>() / z;
                let v = (0..3).map(|k| w[k] * iz[k] * uv[t[k]].1).sum::<f32>() / z;
                tex.sample(u, v)
            });
        }
    }

    /// The picture at `ss` times less resolution: every pixel is the average of an `ss` x `ss` block (supersampling).
    fn resolve(&self, ss: usize) -> Raster {
        if ss <= 1 {
            return Raster {
                w: self.w,
                h: self.h,
                y0: self.y0,
                px: self.px.clone(),
                z: Vec::new(),
            };
        }
        let (w, h) = (self.w / ss, self.h / ss);
        let n = (ss * ss) as u32;
        let mut px = Vec::with_capacity(w * h);
        let mut sums = vec![[0u32; 3]; w];
        for y in 0..h {
            sums.iter_mut().for_each(|s| *s = [0; 3]);
            for dy in 0..ss {
                let row = &self.px[(y * ss + dy) * self.w..][..w * ss];
                for (sum, block) in sums.iter_mut().zip(row.chunks_exact(ss)) {
                    for p in block {
                        sum[0] += u32::from(p[0]);
                        sum[1] += u32::from(p[1]);
                        sum[2] += u32::from(p[2]);
                    }
                }
            }
            px.extend(sums.iter().map(|s| s.map(|v| ((v + n / 2) / n) as u8)));
        }
        Raster {
            w,
            h,
            y0: self.y0 / ss,
            px,
            z: Vec::new(),
        }
    }

    fn quad(&mut self, cam: &Cam, p: [V; 4], col: Px) {
        let q: Vec<_> = p.iter().filter_map(|&v| cam.project(v)).collect();
        if q.len() == 4 {
            self.tri(q[0], q[1], q[2], col);
            self.tri(q[0], q[2], q[3], col);
        }
    }

    /// An axis-aligned box lit from the upper left front: the top is the brightest face, the right side the darkest.
    fn cube(&mut self, cam: &Cam, mn: V, mx: V, col: Px) {
        let (x0, y0, z0, x1, y1, z1) = (mn.0, mn.1, mn.2, mx.0, mx.1, mx.2);
        self.quad(
            cam,
            [V(x0, y1, z1), V(x1, y1, z1), V(x1, y1, z0), V(x0, y1, z0)],
            shade(col, 1.0),
        );
        self.quad(
            cam,
            [V(x0, y0, z1), V(x1, y0, z1), V(x1, y1, z1), V(x0, y1, z1)],
            shade(col, 0.76),
        );
        self.quad(
            cam,
            [V(x0, y0, z0), V(x0, y0, z1), V(x0, y1, z1), V(x0, y1, z0)],
            shade(col, 0.62),
        );
        self.quad(
            cam,
            [V(x1, y0, z1), V(x1, y0, z0), V(x1, y1, z0), V(x1, y1, z1)],
            shade(col, 0.5),
        );
    }

    /// Sextant glyph, foreground and background of each text cell.
    fn lines(&self) -> Vec<Line<'static>> {
        let rgb = |c: Px| Color::Rgb(c[0], c[1], c[2]);
        (0..self.h / 3)
            .map(|r| {
                Line::from(
                    (0..self.w / 2)
                        .map(|c| {
                            let mut p = [[0u8; 3]; 6];
                            for (i, slot) in p.iter_mut().enumerate() {
                                *slot = self.px[(3 * r + i / 2) * self.w + 2 * c + i % 2];
                            }
                            let (g, fg, bg) = sextant_cell(p);
                            Span::styled(g.to_string(), Style::default().fg(rgb(fg)).bg(rgb(bg)))
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect()
    }
}

/// Room width for `n` desks.
fn room_w(n: usize) -> f32 {
    n.max(6) as f32 * SLOT + 0.8
}

/// Which desk the camera zooms into (x of the desk) and how far along it is (0 = whole room, 1 = on the desk).
type Zoom = (f32, f32);

/// The camera: orbits slowly around the middle of the room, always looking at it from the front and above. With a
/// `zoom` it flies in to one desk.
fn camera(
    cols: usize,
    rows: usize,
    n: usize,
    ms: u64,
    (sx, sy): (usize, usize),
    aspect: f32,
    zoom: Option<Zoom>,
) -> Cam {
    let (cx, t) = zoom.unwrap_or((0.0, 0.0));
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    let (dist, pitch) = (lerp(15.0, 6.5), lerp(0.36, 0.22));
    let yaw = lerp(0.28, 0.16) * (ms as f32 / 3800.0).sin();
    let target = V(lerp(0.0, cx), lerp(2.35, 1.7), lerp(0.2, 0.0));
    let pos = V(
        target.0 + dist * yaw.sin() * pitch.cos(),
        target.1 + dist * pitch.sin(),
        target.2 + dist * yaw.cos() * pitch.cos(),
    );
    let fwd = target.sub(pos).norm();
    let right = fwd.cross(V(0.0, 1.0, 0.0)).norm();
    let up = right.cross(fwd);
    let by_width = cols as f32 * dist / lerp(room_w(n) * 0.9, 3.6);
    let by_height = rows as f32 * aspect * dist / lerp(7.5, 4.4);
    let focal = by_width.min(by_height);
    Cam {
        pos,
        right,
        up,
        fwd,
        focal,
        vy: focal * sy as f32 / aspect,
        w: (cols * sx) as f32,
        h: (rows * sy) as f32,
        sx: sx as f32,
        sy: sy as f32,
    }
}

fn desk_x(i: usize, n: usize) -> f32 {
    (i as f32 - (n as f32 - 1.0) / 2.0) * SLOT
}

fn shell(r: &mut Raster, cam: &Cam, n: usize) {
    const WALL: Px = [52, 60, 84];
    const STRIPE: Px = [66, 76, 106];
    const BASE: Px = [30, 36, 54];
    const FLOOR_A: Px = [92, 98, 116];
    const FLOOR_B: Px = [80, 86, 104];
    let (hw, back, front, high) = (room_w(n) / 2.0, -1.7, 2.8, 4.9);
    // back wall, with a stripe and the baseboard
    r.quad(
        cam,
        [
            V(-hw, 0.0, back),
            V(hw, 0.0, back),
            V(hw, high, back),
            V(-hw, high, back),
        ],
        WALL,
    );
    r.quad(
        cam,
        [
            V(-hw, 1.9, back + 0.01),
            V(hw, 1.9, back + 0.01),
            V(hw, 2.1, back + 0.01),
            V(-hw, 2.1, back + 0.01),
        ],
        STRIPE,
    );
    r.quad(
        cam,
        [
            V(-hw, 0.0, back + 0.01),
            V(hw, 0.0, back + 0.01),
            V(hw, 0.3, back + 0.01),
            V(-hw, 0.3, back + 0.01),
        ],
        BASE,
    );
    // side walls
    for (x, k) in [(-hw, 0.8), (hw, 0.62)] {
        r.quad(
            cam,
            [
                V(x, 0.0, front),
                V(x, 0.0, back),
                V(x, high, back),
                V(x, high, front),
            ],
            shade(WALL, k),
        );
    }
    // windows high on the back wall: one over each desk, so the workers stay clear of them
    for i in 0..6 {
        let cx = desk_x(i, 6);
        if cx < 1.5 {
            continue; // the wall monitor and the clock hang there
        }
        r.quad(
            cam,
            [
                V(cx - 0.9, 2.45, back + 0.02),
                V(cx + 0.9, 2.45, back + 0.02),
                V(cx + 0.9, 3.25, back + 0.02),
                V(cx - 0.9, 3.25, back + 0.02),
            ],
            [150, 196, 245],
        );
        r.quad(
            cam,
            [
                V(cx - 0.04, 2.45, back + 0.03),
                V(cx + 0.04, 2.45, back + 0.03),
                V(cx + 0.04, 3.25, back + 0.03),
                V(cx - 0.04, 3.25, back + 0.03),
            ],
            BASE,
        );
    }
    // checkered floor
    let tiles = (room_w(n) * 1.0).round() as i32;
    for tx in 0..tiles {
        for tz in 0..((front - back) as i32 + 1) {
            let (x, z) = (-hw + tx as f32 * hw * 2.0 / tiles as f32, back + tz as f32);
            let dx = hw * 2.0 / tiles as f32;
            r.quad(
                cam,
                [
                    V(x, 0.0, z + 1.0),
                    V(x + dx, 0.0, z + 1.0),
                    V(x + dx, 0.0, z),
                    V(x, 0.0, z),
                ],
                if (tx + tz) % 2 == 0 { FLOOR_A } else { FLOOR_B },
            );
        }
    }
}

// ---------- the wall: information as objects of the room ----------

/// 5x7 pixel font: rows are `/`-separated, `#` is a lit pixel.
const FONT: &[(char, &str)] = &[
    ('0', ".###./#...#/#..##/#.#.#/##..#/#...#/.###."),
    ('1', "..#../.##../..#../..#../..#../..#../.###."),
    ('2', ".###./#...#/....#/...#./..#../.#.../#####"),
    ('3', ".###./#...#/....#/..##./....#/#...#/.###."),
    ('4', "...#./..##./.#.#./#..#./#####/...#./...#."),
    ('5', "#####/#..../####./....#/....#/#...#/.###."),
    ('6', "..##./.#.../#..../####./#...#/#...#/.###."),
    ('7', "#####/....#/...#./..#../.#.../.#.../.#..."),
    ('8', ".###./#...#/#...#/.###./#...#/#...#/.###."),
    ('9', ".###./#...#/#...#/.####/....#/...#./.##.."),
    ('A', ".###./#...#/#...#/#####/#...#/#...#/#...#"),
    ('B', "####./#...#/#...#/####./#...#/#...#/####."),
    ('C', ".###./#...#/#..../#..../#..../#...#/.###."),
    ('D', "####./#...#/#...#/#...#/#...#/#...#/####."),
    ('E', "#####/#..../#..../####./#..../#..../#####"),
    ('F', "#####/#..../#..../####./#..../#..../#...."),
    ('G', ".###./#...#/#..../#.###/#...#/#...#/.###."),
    ('H', "#...#/#...#/#...#/#####/#...#/#...#/#...#"),
    ('I', ".###./..#../..#../..#../..#../..#../.###."),
    ('J', "..###/...#./...#./...#./...#./#..#./.##.."),
    ('K', "#...#/#..#./#.#../##.../#.#../#..#./#...#"),
    ('L', "#..../#..../#..../#..../#..../#..../#####"),
    ('M', "#...#/##.##/#.#.#/#.#.#/#...#/#...#/#...#"),
    ('N', "#...#/##..#/#.#.#/#..##/#...#/#...#/#...#"),
    ('O', ".###./#...#/#...#/#...#/#...#/#...#/.###."),
    ('P', "####./#...#/#...#/####./#..../#..../#...."),
    ('Q', ".###./#...#/#...#/#...#/#.#.#/#..#./.##.#"),
    ('R', "####./#...#/#...#/####./#.#../#..#./#...#"),
    ('S', ".####/#..../#..../.###./....#/....#/####."),
    ('T', "#####/..#../..#../..#../..#../..#../..#.."),
    ('U', "#...#/#...#/#...#/#...#/#...#/#...#/.###."),
    ('V', "#...#/#...#/#...#/#...#/#...#/.#.#./..#.."),
    ('W', "#...#/#...#/#...#/#.#.#/#.#.#/##.##/#...#"),
    ('X', "#...#/#...#/.#.#./..#../.#.#./#...#/#...#"),
    ('Y', "#...#/#...#/.#.#./..#../..#../..#../..#.."),
    ('Z', "#####/....#/...#./..#../.#.../#..../#####"),
    (':', "...../..#../..#../...../..#../..#../....."),
    ('%', "##..#/##..#/...#./..#../.#.../#..##/#..##"),
    ('.', "...../...../...../...../...../.##../.##.."),
    ('/', "....#/....#/...#./..#../.#.../#..../#...."),
    ('+', "...../..#../..#../#####/..#../..#../....."),
    ('-', "...../...../...../#####/...../...../....."),
    ('#', ".#.#./.#.#./#####/.#.#./#####/.#.#./.#.#."),
    ('~', "...../...../.##.#/#.##./...../...../....."),
];

/// Width of `s` in room units with pixels of size `px` (one pixel of spacing between letters).
fn text_w(s: &str, px: f32) -> f32 {
    s.chars().count() as f32 * 6.0 * px - px
}

/// A picture that gets pasted on a wall screen: text and bars are drawn into it with a crisp pixel font and the
/// rasterizer then maps it with perspective and filtering, so the letters stay legible instead of being a few
/// flat-shaded quads that alias.
struct Tex {
    w: usize,
    h: usize,
    /// Texels per room unit.
    tpu: f32,
    px: Vec<Px>,
}

impl Tex {
    /// A `w` x `h` (room units) picture.
    fn new(w: f32, h: f32, tpu: f32, bg: Px) -> Self {
        let (tw, th) = ((w * tpu).round() as usize, (h * tpu).round() as usize);
        Self {
            w: tw.max(1),
            h: th.max(1),
            tpu,
            px: vec![bg; tw.max(1) * th.max(1)],
        }
    }

    /// A rectangle: left and top edge at (`x`, `y`) counted from the top-left corner, in room units.
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Px) {
        let t = |v: f32| (v * self.tpu).round().max(0.0) as usize;
        let (x0, y0) = (t(x), t(y));
        let (x1, y1) = (
            (t(x) + t(w).max(1)).min(self.w),
            (t(y) + t(h).max(1)).min(self.h),
        );
        for yy in y0..y1 {
            self.px[yy * self.w + x0..yy * self.w + x1].fill(col);
        }
    }

    /// `s` with the top-left corner at (`x`, `y`) and font pixels of `px` room units.
    fn text(&mut self, x: f32, y: f32, px: f32, s: &str, col: Px) {
        for (k, ch) in s.to_uppercase().chars().enumerate() {
            let Some((_, g)) = FONT.iter().find(|(c, _)| *c == ch) else {
                continue;
            };
            for (row, line) in g.split('/').enumerate() {
                for (cx, b) in line.bytes().enumerate() {
                    if b == b'#' {
                        self.rect(
                            x + (k * 6 + cx) as f32 * px,
                            y + row as f32 * px,
                            px,
                            px,
                            col,
                        );
                    }
                }
            }
        }
    }

    /// Bilinear sample at (`u`, `v`) in 0..1 (fixed point: this runs once per screen pixel of every wall screen).
    fn sample(&self, u: f32, v: f32) -> Px {
        let fx = (u * self.w as f32 - 0.5).clamp(0.0, self.w as f32 - 1.0);
        let fy = (v * self.h as f32 - 0.5).clamp(0.0, self.h as f32 - 1.0);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (
            ((fx - x0 as f32) * 256.0) as u32,
            ((fy - y0 as f32) * 256.0) as u32,
        );
        let (p00, p10) = (self.px[y0 * self.w + x0], self.px[y0 * self.w + x1]);
        let (p01, p11) = (self.px[y1 * self.w + x0], self.px[y1 * self.w + x1]);
        let ch = |c: usize| {
            let top = u32::from(p00[c]) * (256 - tx) + u32::from(p10[c]) * tx;
            let bot = u32::from(p01[c]) * (256 - tx) + u32::from(p11[c]) * tx;
            ((top * (256 - ty) + bot * ty) >> 16) as u8
        };
        [ch(0), ch(1), ch(2)]
    }
}

/// Font pixels are drawn this big in room units for the small wall text.
const FONT_PX: f32 = 0.032;

/// Texels per room unit for the wall screens: a font pixel gets as many texels as it has raster pixels on screen (so
/// the letters are neither blurred when the camera flies in nor wasted when it is far).
fn wall_tpu(cam: &Cam, back: f32) -> f32 {
    let (a, b) = (
        cam.project(V(0.0, 4.0, back)),
        cam.project(V(1.0, 4.0, back)),
    );
    let ppu = match (a, b) {
        (Some(a), Some(b)) => (b.0 - a.0).hypot(b.1 - a.1),
        _ => 100.0,
    };
    (FONT_PX * ppu).round().clamp(4.0, 12.0) / FONT_PX
}

/// Pastes `tex` on the back wall: its top-left corner at (`x`, `y`) and its size in room units.
fn paste(r: &mut Raster, cam: &Cam, (x, y, z): (f32, f32, f32), tex: &Tex) {
    let (w, h) = (tex.w as f32 / tex.tpu, tex.h as f32 / tex.tpu);
    r.tex_quad(
        cam,
        [
            V(x, y, z),
            V(x + w, y, z),
            V(x + w, y - h, z),
            V(x, y - h, z),
        ],
        tex,
    );
}

/// State of the tests of the selected agent, for the status monitor.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) enum Tests {
    #[default]
    None,
    Running,
    Passed,
    Failed,
}

/// What the selected agent shows on the changes whiteboard and the status monitor.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Board {
    /// `#N` of the agent.
    pub num: usize,
    /// Files added, modified and removed.
    pub files: [usize; 3],
    /// Lines added and removed.
    pub lines: [usize; 2],
    pub tests: Tests,
    pub subs: usize,
    pub attention: bool,
}

/// What the wall shows: the context of each desk's session, the time and the selected agent's board and status.
#[derive(Debug, Default, Clone)]
pub(super) struct Props {
    pub board: Option<Board>,
    /// `#N` label and context percentage (`None` = not measured yet) of each shown desk.
    pub ctx: Vec<(usize, Option<f64>)>,
    pub clock: String,
    /// The camera is flying to a desk.
    pub zoom: Option<Zoom>,
}

/// Colour of cell `i` (0..10) of a usage bar, the same gradient as the status line.
fn cell_col(i: usize) -> Px {
    match i {
        0..=4 => [61, 214, 140],
        5 | 6 => [245, 165, 36],
        7 | 8 => [242, 122, 73],
        _ => [240, 80, 110],
    }
}

const BACK: f32 = -1.7;
const SCREEN: Px = [14, 20, 32];
const DIM: Px = [150, 160, 184];
const BRIGHT: Px = [230, 236, 246];

/// A frame on the back wall, `x0..x0+w` wide and `3.1..4.8` high, and the textured screen inside it (`inset` from the
/// frame); `draw` fills the picture, whose size in room units it gets.
fn framed(
    r: &mut Raster,
    cam: &Cam,
    (x0, w): (f32, f32),
    frame: Px,
    inset: (f32, f32),
    bg: Px,
    draw: impl FnOnce(&mut Tex),
) {
    r.cube(cam, V(x0, 3.1, BACK), V(x0 + w, 4.8, BACK + 0.15), frame);
    let (iw, ih) = (w - 2.0 * inset.0, 1.7 - 2.0 * inset.1);
    let mut t = Tex::new(iw, ih, wall_tpu(cam, BACK), bg);
    draw(&mut t);
    paste(r, cam, (x0 + inset.0, 4.8 - inset.1, BACK + 0.2), &t);
}

fn wall_props(r: &mut Raster, cam: &Cam, n: usize, p: &Props) {
    let hw = room_w(n) / 2.0;
    let px = FONT_PX;
    // context monitor, left
    framed(r, cam, (-hw + 0.5, 3.9), BEZEL, (0.12, 0.12), SCREEN, |t| {
        t.text(0.13, 0.10, px, "CONTEXTO", DIM);
        for (k, (num, pct)) in p.ctx.iter().take(5).enumerate() {
            let y = 0.38 + k as f32 * 0.28;
            t.text(0.13, y, px, &format!("#{num}"), [240, 190, 90]);
            let filled = pct.map_or(0, |v| ((v / 10.0).ceil() as usize).min(10));
            for c in 0..10 {
                let col = if c < filled {
                    cell_col(c)
                } else {
                    [52, 58, 74]
                };
                t.rect(0.73 + c as f32 * 0.18, y, 0.14, 0.2, col);
            }
            let s = pct.map_or("--".to_string(), |v| format!("{v:.0}%"));
            t.text(2.83, y, px, &s, BRIGHT);
        }
    });
    if let Some(b) = &p.board {
        changes_board(r, cam, hw - 7.8, b);
        status_monitor(r, cam, hw - 3.7, b);
    }
    // clock, centre
    let ck = 0.072;
    let tw = text_w(&p.clock, ck);
    let (x0, w) = (-tw / 2.0 - 0.3, tw + 0.6);
    r.cube(cam, V(x0, 3.5, BACK), V(x0 + w, 4.55, BACK + 0.15), BEZEL);
    let mut t = Tex::new(tw + 0.36, 0.81, wall_tpu(cam, BACK), SCREEN);
    t.text(0.18, 0.13, ck, &p.clock, AMBER);
    paste(r, cam, (-tw / 2.0 - 0.18, 4.43, BACK + 0.2), &t);
}

/// The whiteboard with the files and lines the selected agent changed (the old "Mudanças" card).
fn changes_board(r: &mut Raster, cam: &Cam, x0: f32, b: &Board) {
    let ink = [60, 70, 90];
    framed(
        r,
        cam,
        (x0, 3.8),
        [196, 200, 210],
        (0.1, 0.1),
        [236, 240, 246],
        |t| {
            t.text(0.15, 0.12, FONT_PX, &format!("MUDANCAS #{}", b.num), ink);
            let rows = [
                (format!("+{} NOVOS", b.files[0]), [30, 150, 90]),
                (format!("~{} EDITADOS", b.files[1]), [200, 120, 10]),
                (format!("-{} REMOVIDOS", b.files[2]), [200, 50, 70]),
                (format!("+{} -{} LINHAS", b.lines[0], b.lines[1]), ink),
            ];
            for (k, (s, col)) in rows.iter().enumerate() {
                t.text(0.15, 0.4 + k as f32 * 0.28, FONT_PX, s, *col);
            }
        },
    );
}

/// The monitor with what is running now: tests, subagents and anything waiting for the user.
fn status_monitor(r: &mut Raster, cam: &Cam, x0: f32, b: &Board) {
    framed(r, cam, (x0, 3.3), BEZEL, (0.12, 0.12), SCREEN, |t| {
        t.text(0.13, 0.10, FONT_PX, &format!("STATUS #{}", b.num), DIM);
        let (tests, tcol) = match b.tests {
            Tests::None => ("NENHUM", DIM),
            Tests::Running => ("RODANDO", AMBER),
            Tests::Passed => ("PASSOU", GREEN),
            Tests::Failed => ("FALHOU", [240, 80, 110]),
        };
        let subs = if b.subs > 0 {
            (b.subs.to_string(), AMBER)
        } else {
            ("0".to_string(), DIM)
        };
        let att = if b.attention {
            ("SIM", AMBER)
        } else {
            ("NAO", GREEN)
        };
        let rows = [
            ("TESTES", tests.to_string(), tcol),
            ("SUBAG.", subs.0, subs.1),
            ("ATENCAO", att.0.to_string(), att.1),
        ];
        for (k, (label, value, col)) in rows.iter().enumerate() {
            let y = 0.38 + k as f32 * 0.28;
            t.text(0.13, y, FONT_PX, label, BRIGHT);
            t.text(1.60, y, FONT_PX, value, *col);
        }
    });
}

/// One workstation: rug, chair, worker, desk, monitor, and whatever the state adds (wave, confetti, sleep, drones).
fn workstation(
    r: &mut Raster,
    cam: &Cam,
    cx: f32,
    (profile, state, selected, subs): (&str, AgentState, bool, usize),
    (seed, f): (usize, usize),
    ms: u64,
    accent: Px,
) {
    let shirt = look(profile).shirt;
    // rug: the account's color, the selected one lit with the accent
    let rug = mix(if selected { accent } else { shirt }, [86, 92, 110], 0.55);
    r.quad(
        cam,
        [
            V(cx - 1.4, 0.02, 1.2),
            V(cx + 1.4, 0.02, 1.2),
            V(cx + 1.4, 0.02, -1.0),
            V(cx - 1.4, 0.02, -1.0),
        ],
        rug,
    );
    // shadow under the chair
    r.quad(
        cam,
        [
            V(cx - 1.4, 0.03, 1.2),
            V(cx + 1.5, 0.03, 1.2),
            V(cx + 1.5, 0.03, -0.1),
            V(cx - 1.4, 0.03, -0.1),
        ],
        shade(rug, 0.7),
    );
    // the worker, chair included: one voxel model
    voxel::worker(state, seed, f, ms, shirt).draw(r, cam, V(cx - 1.2, 0.0, -1.0));

    // desk, keyboard, mug and a little plant
    r.cube(cam, V(cx - 1.3, 0.0, 0.0), V(cx + 1.3, 0.86, 1.0), WOOD);
    r.cube(
        cam,
        V(cx - 1.3, 0.78, 0.0),
        V(cx + 1.3, 0.9, 1.0),
        shade(WOOD, 1.08),
    );
    r.cube(cam, V(cx - 0.95, 0.9, 0.3), V(cx - 0.05, 0.96, 0.8), KEYS);
    r.cube(
        cam,
        V(cx - 1.22, 0.9, 0.55),
        V(cx - 1.02, 1.08, 0.75),
        [230, 232, 238],
    );
    r.cube(
        cam,
        V(cx + 1.0, 0.9, 0.1),
        V(cx + 1.25, 1.02, 0.32),
        [150, 96, 62],
    );
    r.cube(
        cam,
        V(cx + 1.04, 1.02, 0.14),
        V(cx + 1.21, 1.3, 0.28),
        [60, 150, 90],
    );
    r.cube(
        cam,
        V(cx + 0.98, 1.16, 0.12),
        V(cx + 1.27, 1.26, 0.3),
        [80, 180, 108],
    );

    // confetti over the cheering worker
    if state == AgentState::Completed {
        for i in 0..7usize {
            let x = cx - 1.2 + ((i * 37 + 11) % 24) as f32 / 10.0;
            let y = 3.6 - (((f * 9 + i * 13) % 34) as f32) / 10.0;
            r.cube(
                cam,
                V(x, y, -0.6),
                V(x + 0.14, y + 0.14, -0.46),
                CONFETTI[i % CONFETTI.len()],
            );
        }
    }

    // monitor: its screen shows the state
    r.cube(cam, V(cx + 0.55, 0.9, 0.4), V(cx + 0.75, 1.1, 0.6), BEZEL);
    r.cube(cam, V(cx + 0.1, 1.1, 0.42), V(cx + 1.2, 1.95, 0.55), BEZEL);
    let sz = 0.56;
    let screen = |r: &mut Raster, x0: f32, y0: f32, x1: f32, y1: f32, c: Px| {
        r.quad(
            cam,
            [
                V(cx + x0, y0, sz),
                V(cx + x1, y0, sz),
                V(cx + x1, y1, sz),
                V(cx + x0, y1, sz),
            ],
            c,
        );
    };
    match state {
        AgentState::Working => {
            screen(r, 0.17, 1.17, 1.13, 1.88, [18, 26, 38]);
            for l in 0..4usize {
                let len = 0.3 + ((l + f) % 3) as f32 * 0.22;
                let c = if l % 2 == 0 { GREEN } else { [96, 165, 250] };
                screen(
                    r,
                    0.24,
                    1.75 - l as f32 * 0.16,
                    0.24 + len,
                    1.82 - l as f32 * 0.16,
                    c,
                );
            }
        }
        AgentState::Idle => screen(r, 0.17, 1.17, 1.13, 1.88, [20, 24, 36]),
        AgentState::Attention => screen(
            r,
            0.17,
            1.17,
            1.13,
            1.88,
            if f.is_multiple_of(2) {
                [170, 50, 56]
            } else {
                [214, 150, 30]
            },
        ),
        AgentState::Completed => {
            screen(r, 0.17, 1.17, 1.13, 1.88, [28, 120, 80]);
            screen(r, 0.34, 1.4, 0.5, 1.56, WHITE);
            screen(r, 0.5, 1.3, 0.66, 1.46, WHITE);
            screen(r, 0.66, 1.4, 0.98, 1.72, WHITE);
        }
    }

    // subagents: little drones over the worker
    for k in 0..subs.min(3) {
        let bob = (((ms / 300) as usize + k) % 2) as f32 * 0.12;
        let x = cx - 1.0 + k as f32 * 0.75;
        let y = 3.0 + bob;
        r.cube(
            cam,
            V(x, y, -0.6),
            V(x + 0.55, y + 0.28, -0.1),
            [150, 160, 184],
        );
        r.cube(
            cam,
            V(x + 0.2, y + 0.28, -0.4),
            V(x + 0.35, y + 0.42, -0.3),
            [92, 100, 124],
        );
        let led = if (ms / 150 + k as u64).is_multiple_of(2) {
            GREEN
        } else {
            WHITE
        };
        r.cube(
            cam,
            V(x + 0.2, y + 0.08, -0.1),
            V(x + 0.35, y + 0.2, -0.06),
            led,
        );
    }
}

/// The 3D room of `agents` (profile, state, selected, subagents): `cols` x `rows` text cells.
/// How finely the picture is drawn.
#[derive(Clone, Copy)]
struct Res {
    /// Raster pixels per text column and per text row.
    sub: (usize, usize),
    /// Supersampling: drawn this many times wider and taller, then averaged down.
    ss: usize,
    /// Height over width of a text cell on screen.
    aspect: f32,
    /// The theme's colour filter over the finished picture (real pixels only).
    grade: Option<grade::Palette>,
}

fn scene(
    cols: usize,
    rows: usize,
    agents: &[(&str, AgentState, bool, usize)],
    ms: u64,
    accent: Px,
    sub: (usize, usize),
    props: &Props,
) -> (Raster, Cam) {
    let res = Res {
        sub,
        ss: 1,
        aspect: 2.0,
        grade: None,
    };
    scene_at(cols, rows, agents, ms, accent, res, props)
}

fn scene_at(
    cols: usize,
    rows: usize,
    agents: &[(&str, AgentState, bool, usize)],
    ms: u64,
    accent: Px,
    res: Res,
    props: &Props,
) -> (Raster, Cam) {
    let n = agents.len();
    let ss = res.ss;
    let (sx, sy) = (res.sub.0 * ss, res.sub.1 * ss);
    let cam = camera(cols, rows, n, ms, (sx, sy), res.aspect, props.zoom);
    let (w, rows_out) = (cols * sx, rows * res.sub.1);
    // a big picture is drawn in horizontal bands, one thread each (the scene is the same, each keeps only its rows)
    let bands = if w * rows_out * ss > 700_000 {
        std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 8))
    } else {
        1
    };
    let per = rows_out.div_ceil(bands);
    let filter = res.grade.as_ref().map(grade::Grade::new);
    let draw = |o0: usize, o1: usize| {
        let mut r = Raster::band(w, o0 * ss, (o1 - o0) * ss, [22, 24, 34]);
        shell(&mut r, &cam, n);
        wall_props(&mut r, &cam, n, props);
        for (i, &a) in agents.iter().enumerate() {
            let f = frame_index(a.1, ms, 4);
            workstation(&mut r, &cam, desk_x(i, n), a, (i, f), ms, accent);
        }
        let mut band = r.resolve(ss);
        if let Some(g) = &filter {
            g.apply(&mut band.px);
        }
        band
    };
    let spans: Vec<_> = (0..bands)
        .map(|b| (b * per, ((b + 1) * per).min(rows_out)))
        .filter(|(a, b)| a < b)
        .collect();
    let parts: Vec<Raster> = if spans.len() == 1 {
        vec![draw(0, rows_out)]
    } else {
        std::thread::scope(|sc| {
            let handles: Vec<_> = spans
                .iter()
                .map(|&(a, b)| {
                    let draw = &draw;
                    sc.spawn(move || draw(a, b))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        })
    };
    let mut out = Raster {
        w: w / ss,
        h: 0,
        y0: 0,
        px: Vec::with_capacity(w / ss * rows_out),
        z: Vec::new(),
    };
    for p in parts {
        out.h += p.h;
        out.px.extend(p.px);
    }
    (out, cam)
}

thread_local! {
    /// The last picture and what it was made from: the same frame is not drawn (or sent) twice.
    static IMAGE: std::cell::RefCell<Option<(String, std::sync::Arc<Vec<u8>>)>> = const { std::cell::RefCell::new(None) };
}

/// How long the camera takes to fly to a desk (and back).
const ZOOM_MS: u64 = 450;

/// The agent in focus: the camera sits on its desk and a card shows everything about it.
struct Focus {
    on: bool,
    /// Session being looked at (kept while the camera flies back out).
    idx: usize,
    since: u64,
    /// Clickable cells of each desk the last time the whole room was drawn: (area, session).
    hits: Vec<(Rect, usize)>,
}

static FOCUS: std::sync::Mutex<Focus> = std::sync::Mutex::new(Focus {
    on: false,
    idx: 0,
    since: 0,
    hits: Vec::new(),
});

fn focus() -> std::sync::MutexGuard<'static, Focus> {
    FOCUS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts the camera on session `idx`.
pub(crate) fn focus_on(idx: usize) {
    let mut f = focus();
    if !f.on {
        f.since = now_ms();
    }
    (f.on, f.idx) = (true, idx);
}

/// Flies back out to the whole room.
pub(crate) fn focus_off() {
    let mut f = focus();
    if f.on {
        (f.on, f.since) = (false, now_ms());
    }
}

pub(crate) fn focused() -> bool {
    focus().on
}

/// The camera is moving: the screen wants a faster redraw.
pub(crate) fn animating() -> bool {
    now_ms().saturating_sub(focus().since) < ZOOM_MS
}

/// Session whose desk is under the text cell (`x`, `y`) of the last whole-room frame.
pub(crate) fn hit(x: u16, y: u16) -> Option<usize> {
    find(&focus().hits, x, y)
}

fn find(hits: &[(Rect, usize)], x: u16, y: u16) -> Option<usize> {
    hits.iter()
        .find(|(r, _)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
        .map(|&(_, i)| i)
}

/// 0 = whole room, 1 = on the desk (eased).
fn zoom_t(f: &Focus, ms: u64) -> f32 {
    let p = (ms.saturating_sub(f.since) as f32 / ZOOM_MS as f32).min(1.0);
    let e = p * p * (3.0 - 2.0 * p);
    if f.on { e } else { 1.0 - e }
}

/// Where the room (picture) and the detail card go when an agent is in focus: side by side when there is width,
/// stacked when there is not, card alone when the room would be a postage stamp.
fn split(body: Rect) -> (Option<Rect>, Rect) {
    let pw = (body.width * 45 / 100).clamp(44, 84);
    if body.width >= pw + 40 {
        let sw = body.width - pw;
        let scene = Rect::new(body.x, body.y, sw, body.height);
        (Some(scene), Rect::new(body.x + sw, body.y, pw, body.height))
    } else {
        let sh = body.height * 2 / 5;
        if sh >= 6 {
            let scene = Rect::new(body.x, body.y, body.width, sh);
            (
                Some(scene),
                Rect::new(body.x, body.y + sh, body.width, body.height - sh),
            )
        } else {
            (None, body)
        }
    }
}

/// Renders the 3D scene into `rect` (real pixels when the terminal takes them, sextants otherwise) and returns the
/// camera that drew it.
fn render_scene(
    f: &mut Frame,
    rect: Rect,
    agents: &[(&str, AgentState, bool, usize)],
    props: &Props,
    th: &Theme,
    ms: u64,
) -> Cam {
    let zoom = props.zoom;
    let (cols, rows) = (usize::from(rect.width), usize::from(rect.height));
    // the picture only changes once per `gfx::frame_ms` (the redraw rate with an image on screen, see `main::run`)
    let step = crate::gfx::frame_ms();
    let ms = ms / step * step;
    if crate::gfx::enabled() {
        // the picture is drawn at the real pixels of the cells, so the terminal does not have to stretch it
        let (cw, ch) = crate::gfx::cell_px()
            .filter(|&(w, h)| (5..=24).contains(&w) && (10..=48).contains(&h))
            .unwrap_or_else(crate::gfx::fallback_cell_px);
        // light mode (WSL): never denser than the old fixed size, so the picture is a third of the bytes
        let (cw, ch) = if crate::gfx::lite() {
            (cw.min(IMG), ch.min(2 * IMG))
        } else {
            (cw, ch)
        };
        let res = Res {
            sub: (cw, ch),
            ss: if cols * rows * cw * ch <= SUPER_MAX_PX {
                SUPER
            } else {
                1
            },
            aspect: ch as f32 / cw as f32,
            grade: Some(grade::Palette {
                // the theme's selection tone, darkened, is the shadow of the ramp
                deep: shade(rgb_of(th.selected_bg), 0.5),
                accent: rgb_of(th.accent),
                accent2: rgb_of(th.accent2),
                light: rgb_of(th.text),
            }),
        };
        // real pixels: the cells under the picture stay blank, the hub paints the image over them
        let blank = Line::from(" ".repeat(cols));
        f.render_widget(Paragraph::new(vec![blank; rows]), rect);
        let key = format!(
            "{cols}x{rows}:{cw}x{ch}:{ms}:{:?}:{agents:?}:{props:?}",
            res.grade
        );
        let (png, fresh) = IMAGE.with(|c| {
            let mut c = c.borrow_mut();
            if let Some((k, p)) = c.as_ref()
                && *k == key
            {
                return (p.clone(), false);
            }
            let (r, _) = scene_at(cols, rows, agents, ms, rgb_of(th.accent), res, props);
            let rgb: Vec<u8> = r.px.iter().flatten().copied().collect();
            let p = std::sync::Arc::new(crate::gfx::png(r.w, r.h, &rgb));
            *c = Some((key, p.clone()));
            (p, true)
        });
        crate::gfx::put(rect, png, fresh);
        camera(cols, rows, agents.len(), ms, res.sub, res.aspect, zoom)
    } else {
        let (r, cam) = scene(cols, rows, agents, ms, rgb_of(th.accent), SEXT, props);
        f.render_widget(Paragraph::new(r.lines()), rect);
        cam
    }
}

/// Draws the 3D room; `false` when the card is too small (the caller falls back to the other rooms).
pub(super) fn draw(
    f: &mut Frame,
    area: Rect,
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    now: i64,
) -> bool {
    if area.width < MIN_W || area.height < MIN_H {
        return false;
    }
    let slots = sessions.len().min(MAX_DESKS);
    let first = (cur + 1).saturating_sub(slots).min(sessions.len() - slots);
    let shown: Vec<usize> = (first..first + slots).collect();
    let real_ms = now_ms();
    // the focus follows `h`/`l`: it is always on the selected agent
    let (in_focus, t) = {
        let mut fo = focus();
        if fo.on {
            fo.idx = cur;
        }
        (fo.on, zoom_t(&fo, real_ms))
    };
    let zoom = if t > 0.0 {
        let idx = focus().idx;
        shown
            .iter()
            .position(|&i| i == idx)
            .map(|k| (desk_x(k, slots), t))
    } else {
        None
    };

    let mut left = Vec::new();
    for r in ["EMPRESA", "PESSOAL"] {
        left.push(profile_badge(r, th));
        left.push(Span::raw(" "));
    }
    let mut right = Vec::new();
    if !in_focus && shown.len() < sessions.len() {
        right.push(Span::styled(
            format!("+{} fora da sala  ", sessions.len() - shown.len()),
            th.muted(),
        ));
    }
    let hint = match (in_focus, sessions.len() > 1) {
        (true, true) => "h/l troca de agente · Esc volta à sala",
        (true, false) => "Esc volta à sala",
        (false, true) => "clique ou Enter foca · h/l troca · e visual",
        (false, false) => "clique ou Enter foca · e visual",
    };
    right.push(Span::styled(hint, th.muted()));
    f.render_widget(
        Paragraph::new(spread(left, right, area.width)),
        Rect::new(area.x, area.y, area.width, 1),
    );

    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
    // the whole room leaves one row under the picture for the labels; the focus gives everything to picture and card
    let (scene_rect, panel_rect) = if in_focus {
        split(body)
    } else {
        let s = Rect::new(body.x, body.y, body.width, body.height - 1);
        (Some(s), Rect::default())
    };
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
    let props = Props {
        ctx: shown
            .iter()
            .map(|&i| (i + 1, sessions[i].snap.ctx_pct))
            .collect(),
        clock: super::hm(now as f64),
        zoom,
        board: Some(board(&sessions[cur], cur)),
    };
    let cam = scene_rect.map(|r| render_scene(f, r, &agents, &props, th, real_ms));
    if in_focus {
        panel(f, panel_rect, sessions, cur, th, now);
    }
    focus().hits.clear();
    let (Some(cam), Some(sr), None, false) = (cam, scene_rect, zoom, in_focus) else {
        return true;
    };

    // one label under each desk, following the camera
    // the room is wider than the desks: the room a label may take is the on-screen distance between two desks
    let at = |k: usize| {
        cam.project(V(desk_x(k, slots), 0.0, 1.1))
            .map_or(0.0, |p| p.0 / cam.sx)
    };
    let slot_w = if slots > 1 {
        ((at(1) - at(0)).abs() as usize).max(8)
    } else {
        usize::from(area.width)
    };
    let y = sr.y + sr.height;
    let mut hits = Vec::new();
    for (k, &i) in shown.iter().enumerate() {
        // the desk on screen: rug on the floor to the top of the monitor
        let corners = [
            (desk_x(k, slots) - 1.3, 3.0, -0.9),
            (desk_x(k, slots) + 1.3, 0.0, 1.1),
        ]
        .map(|(x, y, z)| cam.project(V(x, y, z)));
        if let [Some(a), Some(b)] = corners {
            let (x0, x1) = (
                (a.0.min(b.0) / cam.sx).max(0.0),
                (a.0.max(b.0) / cam.sx).max(0.0),
            );
            let (y0, y1) = (
                (a.1.min(b.1) / cam.sy).max(0.0),
                (a.1.max(b.1) / cam.sy).max(0.0),
            );
            let r = Rect::new(
                sr.x + x0 as u16,
                sr.y + y0 as u16,
                ((x1 - x0) as u16).max(1),
                ((y1 - y0) as u16).max(1),
            );
            hits.push((r.intersection(sr), i));
        }
        let c = &sessions[i];
        let state = c.effective_state(now as f64);
        let mid = at(k) as i32;
        let mark = if sessions.len() > 1 && i == cur {
            "▸"
        } else {
            " "
        };
        let mut spans = vec![
            Span::styled(mark, Style::default().fg(th.accent)),
            Span::styled(format!("#{} ", i + 1), Style::default().fg(th.accent)),
            state_chip(state, th),
        ];
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        let d = doing(c, state, th);
        let text = super::cut(
            d.content.as_ref(),
            (slot_w.saturating_sub(1)).saturating_sub(used + 1),
        );
        if !text.is_empty() {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(text, d.style));
        }
        let w: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        let x0 = (mid - w as i32 / 2).clamp(0, (i32::from(area.width) - w as i32).max(0));
        f.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect::new(area.x + x0 as u16, y, (w as u16).min(area.width), 1),
        );
    }
    focus().hits = hits;
    true
}

fn board(c: &Claude, idx: usize) -> Board {
    let tests = match (&c.running_test, &c.last_test) {
        (Some(_), _) => Tests::Running,
        (None, Some(t)) if t.failed => Tests::Failed,
        (None, Some(_)) => Tests::Passed,
        _ => Tests::None,
    };
    Board {
        num: idx + 1,
        files: [c.snap.added, c.snap.modified, c.snap.removed],
        lines: [c.snap.ins, c.snap.del],
        tests,
        subs: c.subagents,
        attention: c.attention.is_some(),
    }
}

/// A titled rule: `── Agora ────────`.
fn rule(title: &str, width: u16, th: &Theme) -> Line<'static> {
    let head = format!("── {title} ");
    let fill = usize::from(width).saturating_sub(head.chars().count());
    Line::from(vec![
        Span::styled(head, Style::default().fg(th.accent)),
        Span::styled("─".repeat(fill), th.muted()),
    ])
}

/// Everything about one agent: what it is doing and running right now, then the map of the request, the session,
/// the changes and the context.
pub(super) fn panel(
    f: &mut Frame,
    rect: Rect,
    sessions: &[Claude],
    cur: usize,
    th: &Theme,
    now: i64,
) {
    let c = &sessions[cur];
    let state = c.effective_state(now as f64);
    let block = Block::bordered().border_style(Style::default().fg(super::state_color(state, th)));
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    if inner.width < 20 || inner.height < 4 {
        return;
    }
    let s = &c.snap;
    let place: Vec<&str> = [s.repo.as_str(), s.branch.as_str()]
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect();
    let mut head = vec![
        Span::styled(format!("#{} ", cur + 1), super::bold(th.accent)),
        profile_badge(&c.profile, th),
        Span::raw(" "),
        state_chip(state, th),
    ];
    let d = doing(c, state, th);
    head.push(Span::raw(" "));
    head.push(Span::styled(
        super::cut(
            d.content.as_ref(),
            usize::from(inner.width).saturating_sub(24),
        ),
        d.style,
    ));
    let sub = Line::styled(
        super::cut(
            &format!("{} · {}", place.join(" · "), s.model),
            usize::from(inner.width),
        ),
        th.muted(),
    );
    let [top, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
    f.render_widget(Paragraph::new(vec![Line::from(head), sub]), top);

    let wide = body.width >= 72;
    let cols: Vec<Rect> = if wide {
        Layout::horizontal([Constraint::Percentage(52), Constraint::Percentage(48)])
            .spacing(1)
            .split(body)
            .to_vec()
    } else {
        vec![body]
    };
    let w = cols[0].width;
    let mut now_col = vec![rule("Agora", w, th)];
    now_col.extend(super::feed(c, th, now, w, body.height.saturating_sub(9)));
    now_col.push(rule("Rodando", w, th));
    now_col.extend(super::quick(sessions, cur, th, now));

    let w2 = cols.last().map_or(w, |r| r.width);
    let mut rest = vec![rule("Sessão", w2, th)];
    rest.extend(super::session(c, th));
    rest.push(rule("Mudanças", w2, th));
    rest.extend(super::changes(c, th));
    rest.push(rule("Contexto", w2, th));
    rest.extend(super::model(sessions, cur, th, w2));
    rest.push(rule("Mapa do pedido", w2, th));
    rest.extend(super::map(c, th, now, w2));

    if wide {
        f.render_widget(Paragraph::new(now_col), cols[0]);
        f.render_widget(Paragraph::new(rest), cols[1]);
    } else {
        now_col.extend(rest);
        f.render_widget(Paragraph::new(now_col), body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agents() -> Vec<(&'static str, AgentState, bool, usize)> {
        vec![
            ("EMPRESA", AgentState::Working, true, 2),
            ("PESSOAL", AgentState::Attention, false, 0),
            ("EMPRESA", AgentState::Completed, false, 0),
            ("PESSOAL", AgentState::Idle, false, 1),
        ]
    }

    #[test]
    fn the_room_is_drawn_with_depth_and_all_the_colors_of_the_states() {
        let (r, _) = scene(100, 17, &agents(), 0, GREEN, SEXT, &Props::default());
        assert_eq!((r.w, r.h), (200, 51));
        let seen = |c: Px| r.px.contains(&c);
        assert!(
            seen(shade(look("EMPRESA").shirt, 0.76)) && seen(shade(look("PESSOAL").shirt, 0.76))
        );
        assert!(seen(AMBER), "attention bubble");
        // the room fills the picture: most pixels are something other than the empty background
        assert!(r.px.iter().filter(|p| **p != [22, 24, 34]).count() > r.w * r.h / 2);
    }

    #[test]
    fn zooming_on_a_desk_changes_the_picture() {
        let (a, _) = scene(100, 17, &agents(), 0, GREEN, SEXT, &Props::default());
        let zoomed = Props {
            zoom: Some((desk_x(1, 4), 1.0)),
            ..Props::default()
        };
        let (b, _) = scene(100, 17, &agents(), 0, GREEN, SEXT, &zoomed);
        assert_ne!(a.px, b.px);
    }

    #[test]
    fn the_zoom_eases_in_on_focus_and_out_when_it_ends() {
        let mk = |on| Focus {
            on,
            idx: 0,
            since: 1000,
            hits: Vec::new(),
        };
        assert_eq!(zoom_t(&mk(true), 1000), 0.0);
        assert_eq!(zoom_t(&mk(true), 1000 + ZOOM_MS), 1.0);
        let mid = zoom_t(&mk(true), 1000 + ZOOM_MS / 2);
        assert!((mid - 0.5).abs() < 0.01);
        assert_eq!(zoom_t(&mk(false), 1000), 1.0);
        assert_eq!(zoom_t(&mk(false), 1000 + ZOOM_MS * 3), 0.0);
    }

    #[test]
    fn the_card_goes_beside_the_room_stacked_under_it_or_alone() {
        let (s, p) = split(Rect::new(0, 0, 160, 30));
        let s = s.unwrap();
        assert_eq!((s.x, p.x + p.width, s.width + p.width), (0, 160, 160));
        assert!(p.width >= 44 && s.width >= 40);
        let (s, p) = split(Rect::new(0, 0, 80, 40));
        assert_eq!((s.unwrap().height, p.y), (16, 16));
        let (s, p) = split(Rect::new(0, 0, 80, 12));
        assert!(s.is_none() && p.height == 12);
    }

    #[test]
    fn a_click_finds_the_desk_under_it() {
        let hits = [(Rect::new(10, 5, 8, 6), 2), (Rect::new(20, 5, 8, 6), 3)];
        assert_eq!(find(&hits, 10, 5), Some(2));
        assert_eq!(find(&hits, 27, 10), Some(3));
        assert_eq!(find(&hits, 18, 5), None);
        assert_eq!(find(&hits, 10, 11), None);
    }

    #[test]
    fn the_camera_orbits_so_two_moments_differ() {
        let (a, _) = scene(100, 17, &agents(), 0, GREEN, SEXT, &Props::default());
        let (b, _) = scene(100, 17, &agents(), 3000, GREEN, SEXT, &Props::default());
        assert_ne!(a.px, b.px);
    }

    #[test]
    fn each_state_animates() {
        for st in [
            AgentState::Working,
            AgentState::Attention,
            AgentState::Completed,
            AgentState::Idle,
        ] {
            let ag = [("EMPRESA", st, true, 0)];
            let (a, _) = scene(60, 10, &ag, 0, GREEN, SEXT, &Props::default());
            let (b, _) = scene(
                60,
                10,
                &ag,
                super::super::frame_ms(st),
                GREEN,
                SEXT,
                &Props::default(),
            );
            assert_ne!(a.px, b.px, "{st:?}");
        }
    }

    /// `ROOM_DUMP=/path/dir cargo test dump_3d -- --ignored` writes PPMs to look at the art.
    #[test]
    #[ignore]
    fn dump_3d() {
        let Ok(dir) = std::env::var("ROOM_DUMP") else {
            return;
        };
        for (i, ms) in [0u64, 1500, 3000, 6000].into_iter().enumerate() {
            let (r, _) = scene(100, 17, &agents(), ms, GREEN, SEXT, &Props::default());
            let mut out = format!("P6\n{} {}\n255\n", r.w, r.h).into_bytes();
            out.extend(r.px.iter().flatten());
            std::fs::write(format!("{dir}/r3d{i}.ppm"), out).unwrap();
            let pr = Props {
                ctx: vec![
                    (1, Some(9.0)),
                    (2, Some(62.0)),
                    (3, Some(88.0)),
                    (4, Some(97.0)),
                ],
                clock: "11:35".into(),
                zoom: None,
                board: Some(Board {
                    num: 1,
                    files: [3, 5, 0],
                    lines: [120, 45],
                    tests: Tests::Running,
                    subs: 2,
                    attention: false,
                }),
            };
            let (h, _) = scene(170, 26, &agents(), ms, GREEN, (IMG, 2 * IMG), &pr);
            let rgb: Vec<u8> = h.px.iter().flatten().copied().collect();
            std::fs::write(format!("{dir}/hi{i}.png"), crate::gfx::png(h.w, h.h, &rgb)).unwrap();
            let zp = Props {
                zoom: Some((desk_x(1, 4), 1.0)),
                ..pr.clone()
            };
            let (z, _) = scene(90, 30, &agents(), ms, GREEN, (IMG, 2 * IMG), &zp);
            let rgb: Vec<u8> = z.px.iter().flatten().copied().collect();
            std::fs::write(
                format!("{dir}/zoom{i}.png"),
                crate::gfx::png(z.w, z.h, &rgb),
            )
            .unwrap();
        }
    }

    /// `cargo test --release time_dense -- --ignored --nocapture`: cost of one dense frame (render + PNG).
    #[test]
    #[ignore]
    fn time_dense() {
        let res = Res {
            sub: (14, 28),
            ss: SUPER,
            aspect: 2.0,
            grade: None,
        };
        let t = std::time::Instant::now();
        let (r, _) = scene_at(130, 35, &agents(), 1500, GREEN, res, &Props::default());
        let t1 = t.elapsed();
        let rgb: Vec<u8> = r.px.iter().flatten().copied().collect();
        let p = crate::gfx::png(r.w, r.h, &rgb);
        println!(
            "{}x{} render {:?} png {:?} {} KB",
            r.w,
            r.h,
            t1,
            t.elapsed() - t1,
            p.len() / 1024
        );
    }

    #[test]
    fn bands_drawn_apart_put_back_together_equal_the_whole_picture() {
        let (w, h) = (120, 60);
        let cam = camera(60, 20, 4, 0, (2, 3), 2.0, None);
        let paint = |r: &mut Raster| {
            shell(r, &cam, 4);
            r.cube(&cam, V(-1.0, 0.0, 0.0), V(1.0, 2.0, 1.0), WOOD);
        };
        let mut whole = Raster::band(w, 0, h, [1, 2, 3]);
        paint(&mut whole);
        let mut top = Raster::band(w, 0, 25, [1, 2, 3]);
        let mut bottom = Raster::band(w, 25, h - 25, [1, 2, 3]);
        paint(&mut top);
        paint(&mut bottom);
        let joined: Vec<Px> = top.px.iter().chain(&bottom.px).copied().collect();
        assert_eq!(joined, whole.px);
    }

    #[test]
    fn supersampling_averages_each_block_and_keeps_flat_colors() {
        let mut r = Raster::band(4, 0, 4, [0, 0, 0]);
        for (i, p) in r.px.iter_mut().enumerate() {
            *p = if (i % 4 + i / 4) % 2 == 0 {
                [200, 100, 0]
            } else {
                [0, 0, 0]
            };
        }
        let half = r.resolve(2);
        assert_eq!((half.w, half.h), (2, 2));
        assert!(half.px.iter().all(|p| *p == [100, 50, 0]));
        let flat = Raster::band(4, 0, 4, [7, 8, 9]).resolve(2);
        assert!(flat.px.iter().all(|p| *p == [7, 8, 9]));
    }

    #[test]
    fn a_decal_on_the_same_plane_stays_on_top_whatever_its_triangulation() {
        let cam = camera(60, 20, 4, 0, (2, 3), 2.0, None);
        let mut r = Raster::band(120, 0, 60, [0, 0, 0]);
        let quad = |x: f32, w: f32| {
            [
                V(x, 1.0, 0.0),
                V(x + w, 1.0, 0.0),
                V(x + w, 0.2, 0.0),
                V(x, 0.2, 0.0),
            ]
        };
        r.quad(&cam, quad(-2.0, 4.0), [10, 10, 10]);
        r.quad(&cam, quad(-1.0, 2.0), [200, 0, 0]);
        let mid = cam
            .project(V(0.0, 0.6, 0.0))
            .expect("in front of the camera");
        assert_eq!(r.px[mid.1 as usize * r.w + mid.0 as usize], [200, 0, 0]);
    }

    #[test]
    fn wall_text_is_drawn_into_the_texture_and_sampled_back_crisp() {
        let mut t = Tex::new(1.0, 0.4, 125.0, [0, 0, 0]);
        t.text(0.1, 0.1, FONT_PX, "I", [255, 200, 0]);
        let lit = t.px.iter().filter(|p| **p == [255, 200, 0]).count();
        assert!(lit > 40, "{lit}");
        let i = t.px.iter().position(|p| *p == [255, 200, 0]).unwrap();
        let (x, y) = (i % t.w, i / t.w);
        let got = t.sample((x as f32 + 0.5) / t.w as f32, (y as f32 + 0.5) / t.h as f32);
        assert_eq!(got, [255, 200, 0]);
        // halfway between a lit texel and its dark neighbour the filter blends them
        assert_eq!(t.sample(0.0, 0.0), [0, 0, 0]);
    }

    #[test]
    fn the_picture_is_square_on_screen_for_any_cell_shape() {
        // a unit step along the wall (x) and up the wall (y), seen head-on, takes as many pixels one way as the other
        let cam = camera(100, 30, 4, 0, (10, 21), 2.1, None);
        let c = cam.project(V(0.0, 2.0, -1.7)).unwrap();
        let (dx, dy) = (
            cam.project(V(1.0, 2.0, -1.7)).unwrap(),
            cam.project(V(0.0, 3.0, -1.7)).unwrap(),
        );
        let (px, py) = (
            (dx.0 - c.0).hypot(dx.1 - c.1),
            (dy.0 - c.0).hypot(dy.1 - c.1),
        );
        // the camera looks down at ~0.36 rad, which squeezes the vertical a little: cos(pitch)
        assert!((py / px - 0.36f32.cos()).abs() < 0.06, "{px} {py}");
    }

    #[test]
    fn the_theme_filter_changes_the_colours_but_not_the_size_and_follows_the_theme() {
        let mk = |grade| Res {
            sub: (8, 16),
            ss: 1,
            aspect: 2.0,
            grade,
        };
        let pal = |accent, accent2| {
            Some(grade::Palette {
                deep: [20, 12, 40],
                accent,
                accent2,
                light: [230, 236, 246],
            })
        };
        let run = |res| scene_at(100, 17, &agents(), 0, GREEN, res, &Props::default()).0;
        let (plain, a, b) = (
            run(mk(None)),
            run(mk(pal([0, 240, 255], [255, 42, 160]))),
            run(mk(pal([61, 214, 140], [96, 165, 250]))),
        );
        assert_eq!((a.w, a.h), (plain.w, plain.h));
        assert_ne!(a.px, plain.px);
        assert_ne!(a.px, b.px, "each theme filters in its own colours");
    }
}
