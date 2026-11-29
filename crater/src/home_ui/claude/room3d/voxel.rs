//! Voxel models. A character is a grid of small cubes of one size, each with its own colour: the eyes, the hair and
//! the hands are the same cube as the shirt. The grid is meshed into the faces that show (hidden and back-facing ones
//! are skipped) and every face corner is darkened by the cubes around it (ambient occlusion), which is what gives the
//! blocks their soft, modelled look instead of flat paint.

use super::{AMBER, Cam, HAIRS, Px, Raster, SKINS, V, WHITE, shade};
use crate::home_src::claude::AgentState;

/// Edge of one voxel, in room units.
pub(super) const VOX: f32 = 0.08;

pub(super) struct Vox {
    nx: i32,
    ny: i32,
    nz: i32,
    cells: Vec<Option<Px>>,
}

/// Brightness of a face corner by how many neighbours crowd it (0 = boxed in, 3 = open).
const AO: [f32; 4] = [0.55, 0.72, 0.88, 1.0];

/// Small, stable per-voxel variation (-4..=4) so flat areas read as cloth and skin, not as plastic.
fn jitter(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(73_856_093)
        ^ (y as u32).wrapping_mul(19_349_663)
        ^ (z as u32).wrapping_mul(83_492_791);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    ((h >> 16) % 9) as f32 - 4.0
}

impl Vox {
    pub(super) fn new(nx: i32, ny: i32, nz: i32) -> Self {
        Self {
            nx,
            ny,
            nz,
            cells: vec![None; (nx * ny * nz) as usize],
        }
    }

    fn at(&self, [x, y, z]: [i32; 3]) -> Option<usize> {
        (x >= 0 && y >= 0 && z >= 0 && x < self.nx && y < self.ny && z < self.nz)
            .then(|| ((z * self.ny + y) * self.nx + x) as usize)
    }

    fn solid(&self, p: [i32; 3]) -> bool {
        self.at(p).is_some_and(|i| self.cells[i].is_some())
    }

    pub(super) fn set(&mut self, p: [i32; 3], c: Px) {
        if let Some(i) = self.at(p) {
            self.cells[i] = Some(c);
        }
    }

    /// Fills the box from `a` (inclusive) to `b` (exclusive).
    pub(super) fn fill(&mut self, a: [i32; 3], b: [i32; 3], c: Px) {
        for z in a[2]..b[2] {
            for y in a[1]..b[1] {
                for x in a[0]..b[0] {
                    self.set([x, y, z], c);
                }
            }
        }
    }

    /// Draws the model with its corner (0, 0, 0) at `origin`.
    pub(super) fn draw(&self, r: &mut Raster, cam: &Cam, origin: V) {
        let world = |p: [f32; 3]| {
            V(
                origin.0 + p[0] * VOX,
                origin.1 + p[1] * VOX,
                origin.2 + p[2] * VOX,
            )
        };
        for axis in 0..3usize {
            for s in [-1i32, 1] {
                let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
                // lit from the upper left front, like the cubes of the room
                let light = match (axis, s) {
                    (1, 1) => 1.0,
                    (2, 1) => 0.76,
                    (0, -1) => 0.62,
                    (0, 1) => 0.5,
                    (2, -1) => 0.6,
                    _ => 0.4,
                };
                for z in 0..self.nz {
                    for y in 0..self.ny {
                        for x in 0..self.nx {
                            let p = [x, y, z];
                            let Some(col) = self.at(p).and_then(|i| self.cells[i]) else {
                                continue;
                            };
                            let mut q = p;
                            q[axis] += s;
                            if self.solid(q) {
                                continue;
                            }
                            let mut mid = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                            mid[axis] += 0.5 * s as f32;
                            let to_cam = cam.pos.sub(world(mid));
                            let mut n = [0.0; 3];
                            n[axis] = s as f32;
                            if to_cam.dot(V(n[0], n[1], n[2])) <= 0.0 {
                                continue;
                            }
                            let mut pts = [None; 4];
                            let mut ao = [0usize; 4];
                            for (k, (cu, cw)) in [(0, 0), (1, 0), (1, 1), (0, 1)].iter().enumerate()
                            {
                                let mut c = [p[0], p[1], p[2]];
                                c[axis] += i32::from(s > 0);
                                c[u] += cu;
                                c[w] += cw;
                                pts[k] =
                                    cam.project(world([c[0] as f32, c[1] as f32, c[2] as f32]));
                                let (du, dw) =
                                    (if *cu == 1 { 1 } else { -1 }, if *cw == 1 { 1 } else { -1 });
                                let near = |a: i32, b: i32| {
                                    let mut t = q;
                                    t[u] += a;
                                    t[w] += b;
                                    usize::from(self.solid(t))
                                };
                                let (s1, s2, corner) = (near(du, 0), near(0, dw), near(du, dw));
                                ao[k] = if s1 == 1 && s2 == 1 {
                                    0
                                } else {
                                    3 - (s1 + s2 + corner)
                                };
                            }
                            let [Some(a), Some(b), Some(c), Some(d)] = pts else {
                                continue;
                            };
                            let base = shade(col, light * (1.0 + jitter(x, y, z) * 0.012));
                            let k = ao.map(|a| AO[a]);
                            // split along the diagonal of the darker pair, so the shade does not run across the face
                            if ao[0] + ao[2] > ao[1] + ao[3] {
                                r.tri_lit(b, c, d, base, [k[1], k[2], k[3]]);
                                r.tri_lit(b, d, a, base, [k[1], k[3], k[0]]);
                            } else {
                                r.tri_lit(a, b, c, base, [k[0], k[1], k[2]]);
                                r.tri_lit(a, c, d, base, [k[0], k[2], k[3]]);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A glyph of lit voxels on the plane `z`: `rows` top to bottom, `#` lit, bottom-left at (`x`, `y`).
fn glyph(v: &mut Vox, (x, y, z): (i32, i32, i32), rows: &[&str], c: Px) {
    for (ri, row) in rows.iter().enumerate() {
        for (ci, b) in row.bytes().enumerate() {
            if b == b'#' {
                v.set([x + ci as i32, y + (rows.len() - 1 - ri) as i32, z], c);
            }
        }
    }
}

const PANTS: Px = [44, 50, 70];
const CHAIR: Px = [58, 62, 78];
const CHAIR_D: Px = [40, 44, 58];
const EYE: Px = [24, 28, 40];
const MOUTH: Px = [150, 70, 76];
const MOUTH_OPEN: Px = [90, 30, 40];

/// Size of the grid of a worker, in voxels. Its corner sits at (`cx` - 1.2, 0, -1) in the room.
pub(super) const WORKER: (i32, i32, i32) = (26, 54, 20);

/// One worker seated at a desk (chair included): a different face, hair and skin for each `seed`, and the pose of the
/// `state` (typing, waving for attention, cheering, asleep) at animation frame `f`. `ms` times the blinking.
pub(super) fn worker(state: AgentState, seed: usize, f: usize, ms: u64, shirt: Px) -> Vox {
    let mut v = Vox::new(WORKER.0, WORKER.1, WORKER.2);
    let skin = SKINS[seed % SKINS.len()];
    let skin_d = shade(skin, 0.82);
    let hair = HAIRS[(seed * 3 + 1) % HAIRS.len()];
    let sleeve = shade(shirt, 0.88);
    let asleep = state == AgentState::Idle;
    let fl = f as i32;

    // chair: seat, back, stem and the star of the base
    v.fill([4, 6, 3], [14, 8, 12], CHAIR);
    v.fill([4, 8, 1], [14, 19, 3], CHAIR);
    v.fill([8, 0, 6], [10, 6, 8], CHAIR_D);
    v.fill([5, 0, 6], [13, 1, 8], CHAIR_D);
    v.fill([8, 0, 3], [10, 1, 11], CHAIR_D);
    // legs, torso, shoulders
    v.fill([4, 8, 7], [8, 11, 13], PANTS);
    v.fill([10, 8, 7], [14, 11, 13], PANTS);
    v.fill([4, 8, 6], [14, 19, 11], shirt);
    v.fill([2, 17, 6], [16, 19, 11], shade(shirt, 1.08));
    // placket, collar, neck, name badge
    v.fill([8, 8, 10], [9, 17, 11], shade(shirt, 0.84));
    v.fill([7, 18, 10], [11, 19, 11], skin_d);
    v.fill([8, 17, 10], [10, 18, 11], skin_d);
    v.set([6, 18, 10], shade(shirt, 1.2));
    v.set([11, 18, 10], shade(shirt, 1.2));
    v.fill([7, 19, 7], [11, 21, 10], skin_d);
    v.fill([11, 13, 10], [13, 15, 11], [236, 238, 245]);
    v.set([12, 14, 10], skin_d);

    // head: 8 wide, 9 tall, 7 deep; it drops forward when the agent sleeps
    let (hx, hy, hz) = (5, if asleep { 19 } else { 21 }, if asleep { 7 } else { 5 });
    let h = |a: [i32; 3]| [hx + a[0], hy + a[1], hz + a[2]];
    v.fill(h([0, 0, 0]), h([8, 9, 7]), skin);
    v.fill(h([-1, 2, 3]), h([0, 5, 6]), skin_d);
    v.fill(h([8, 2, 3]), h([9, 5, 6]), skin_d);
    // hair: cap, sideburns and back, then a cut of its own
    v.fill(h([0, 7, 0]), h([8, 9, 7]), hair);
    v.fill(h([0, 6, 4]), h([8, 7, 7]), hair);
    v.fill(h([0, 4, 0]), h([1, 7, 5]), hair);
    v.fill(h([7, 4, 0]), h([8, 7, 5]), hair);
    v.fill(h([0, 1, 0]), h([8, 7, 2]), hair);
    match seed % 4 {
        1 => {
            v.fill(h([0, -7, 0]), h([8, 1, 2]), hair);
            v.fill(h([-1, -4, 0]), h([0, 7, 3]), hair);
            v.fill(h([8, -4, 0]), h([9, 7, 3]), hair);
        }
        2 => {
            v.fill(h([2, 9, 2]), h([6, 11, 5]), hair);
            v.fill(h([3, 11, 3]), h([5, 12, 4]), hair);
        }
        3 => {
            v.fill(h([1, 0, 5]), h([7, 2, 7]), hair);
            v.fill(h([0, 0, 3]), h([1, 3, 7]), hair);
            v.fill(h([7, 0, 3]), h([8, 3, 7]), hair);
        }
        _ => {}
    }
    // face: nose, eyes (white and pupil, shut when asleep or blinking), brows, mouth by state
    v.fill(h([3, 2, 7]), h([5, 4, 8]), shade(skin, 0.9));
    let closed = asleep || (ms / 90).is_multiple_of(44);
    for (white, pupil) in [(1, 2), (5, 6)] {
        if closed {
            v.fill(h([white, 3, 6]), h([pupil + 1, 4, 7]), shade(skin, 0.5));
        } else {
            v.fill(h([white, 3, 6]), h([white + 1, 5, 7]), WHITE);
            v.fill(h([pupil, 3, 6]), h([pupil + 1, 5, 7]), EYE);
        }
    }
    let brow = if state == AgentState::Attention { 6 } else { 5 };
    v.fill(h([1, brow, 6]), h([3, brow + 1, 7]), hair);
    v.fill(h([5, brow, 6]), h([7, brow + 1, 7]), hair);
    match state {
        AgentState::Attention => v.fill(h([3, 0, 6]), h([5, 2, 7]), MOUTH_OPEN),
        AgentState::Completed => {
            v.fill(h([2, 1, 6]), h([6, 2, 7]), MOUTH);
            v.set(h([1, 2, 6]), MOUTH);
            v.set(h([6, 2, 6]), MOUTH);
        }
        AgentState::Idle => v.fill(h([3, 1, 6]), h([5, 2, 7]), MOUTH),
        AgentState::Working => v.fill(h([2, 1, 6]), h([6, 2, 7]), MOUTH),
    }

    // arms: sleeve, forearm and hand, by state
    let typing = |v: &mut Vox, lift: [i32; 2]| {
        for (k, (x0, hand)) in [(2, 3), (14, 12)].into_iter().enumerate() {
            v.fill([x0, 12, 7], [x0 + 2, 17, 10], sleeve);
            v.fill([x0, 12 + lift[k], 10], [x0 + 2, 14 + lift[k], 15], sleeve);
            v.fill([hand, 12 + lift[k], 15], [hand + 3, 13 + lift[k], 19], skin);
        }
    };
    match state {
        AgentState::Working => typing(
            &mut v,
            [i32::from(fl % 3 == 0), i32::from((fl + 1) % 3 == 0)],
        ),
        AgentState::Attention => {
            typing(&mut v, [0, -2]);
            // the right arm up and waving, an alert over it
            v.fill([14, 12, 7], [16, 17, 10], shirt);
            let w = fl % 2;
            v.fill([14 + w, 17, 7], [16 + w, 29, 10], sleeve);
            v.fill([13 + w, 29, 6], [17 + w, 33, 11], skin);
            v.fill([14, 35, 8], [16, 37, 10], AMBER);
            v.fill([14, 38, 8], [16, 44, 10], AMBER);
        }
        AgentState::Completed => {
            for x0 in [2, 14] {
                v.fill([x0, 17, 7], [x0 + 2, 29, 10], sleeve);
                v.fill([x0 - 1, 29, 6], [x0 + 3, 33, 11], skin);
            }
        }
        AgentState::Idle => {
            for x0 in [2, 14] {
                v.fill([x0, 12, 7], [x0 + 2, 17, 10], sleeve);
            }
            v.fill([3, 12, 10], [15, 14, 15], sleeve);
            // Zzz
            let up = (fl % 4) * 3;
            glyph(
                &mut v,
                (18, 30 + up, 7),
                &["###", "..#", ".#.", "###"],
                WHITE,
            );
            glyph(
                &mut v,
                (21, 36 + up, 7),
                &["####", "...#", "..#.", ".#..", "####"],
                WHITE,
            );
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(v: &Vox, c: Px) -> bool {
        v.cells.iter().flatten().any(|p| *p == c)
    }

    #[test]
    fn every_state_has_its_own_voxels() {
        let w = |s| worker(s, 0, 1, 90 * 5, [240, 120, 30]);
        // awake: pupils; asleep: shut eyes and the Zzz
        assert!(has(&w(AgentState::Working), EYE));
        assert!(!has(&w(AgentState::Idle), EYE));
        assert!(has(&w(AgentState::Idle), WHITE));
        // the alert only when the agent needs the user
        assert!(has(&w(AgentState::Attention), AMBER));
        assert!(!has(&w(AgentState::Working), AMBER));
        assert!(!has(&w(AgentState::Completed), AMBER));
    }

    #[test]
    fn a_blink_shuts_the_eyes_for_one_frame() {
        let open = worker(AgentState::Working, 0, 0, 90, [1, 2, 3]);
        let blink = worker(AgentState::Working, 0, 0, 0, [1, 2, 3]);
        assert!(has(&open, EYE) && !has(&blink, EYE));
    }

    #[test]
    fn workers_differ_by_seed_and_fit_the_grid() {
        let a = worker(AgentState::Working, 0, 0, 90, [1, 2, 3]);
        let b = worker(AgentState::Working, 1, 0, 90, [1, 2, 3]);
        assert_ne!(a.cells, b.cells);
        assert_eq!(a.cells.len(), (WORKER.0 * WORKER.1 * WORKER.2) as usize);
        // the highest pose (the alert over a waving hand) still fits: nothing was clipped off the top
        let t = worker(AgentState::Attention, 0, 0, 90, [1, 2, 3]);
        assert!(t.solid([14, 43, 8]));
    }

    #[test]
    fn jitter_stays_small_and_is_stable() {
        for (x, y, z) in [(0, 0, 0), (5, 9, 2), (-3, 40, 17)] {
            let j = jitter(x, y, z);
            assert!((-4.0..=4.0).contains(&j));
            assert_eq!(j, jitter(x, y, z));
        }
    }

    #[test]
    fn a_buried_voxel_adds_no_faces_and_a_lone_one_shows_its_front() {
        let mut solid = Vox::new(3, 3, 3);
        solid.fill([0, 0, 0], [3, 3, 3], [200, 200, 200]);
        let mut lone = Vox::new(3, 3, 3);
        lone.set([1, 1, 1], [200, 200, 200]);
        let cam = super::super::camera(40, 14, 4, 0, (16, 32), 2.0, None);
        // a voxel is small: draw at a fine grid, at the middle of what the camera looks at
        let at = V(-0.12, 2.25, 0.0);
        let mut a = Raster::band(640, 0, 448, [0, 0, 0]);
        let mut b = Raster::band(640, 0, 448, [0, 0, 0]);
        solid.draw(&mut a, &cam, at);
        lone.draw(&mut b, &cam, at);
        let lit = |r: &Raster| r.px.iter().filter(|p| **p != [0, 0, 0]).count();
        assert!(lit(&a) > lit(&b) && lit(&b) > 0);
        // an enclosed hole cannot be seen from outside: the picture is the same as the solid block
        let mut hole = Vox::new(3, 3, 3);
        hole.fill([0, 0, 0], [3, 3, 3], [200, 200, 200]);
        let centre = hole.at([1, 1, 1]).unwrap();
        hole.cells[centre] = None;
        let mut c = Raster::band(640, 0, 448, [0, 0, 0]);
        hole.draw(&mut c, &cam, at);
        assert_eq!(a.px, c.px);
    }
}
