//! A waterfall as a surface seen from a chosen side: frequency across, time in depth,
//! level upwards. Worked out on the processor into plain triangles, so that every
//! renderer draws it.
//!
//! A place on the surface is `u` (frequency, 0 left to 1 right), `v` (time, 0 the back
//! edge to 1 the front one, as first seen) and a level from 0 to 1.

use serde::{Deserialize, Serialize};

/// How wide, deep and (at a height of 1) high the box is.
const SIZE: [f32; 3] = [1.6, 1.0, 1.2];
/// How far the eye is from the middle of the box; nearer exaggerates perspective.
const EYE: f32 = 4.0;

pub const PITCH: [f32; 2] = [5.0, 90.0];
pub const ZOOM: [f32; 2] = [0.4, 8.0];
pub const HEIGHT: [f32; 2] = [0.1, 1.0];

/// Where the surface is seen from.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// Degrees around the upright axis; 0 looks straight at the front edge.
    pub yaw: f32,
    /// Degrees above the floor.
    pub pitch: f32,
    pub zoom: f32,
    /// Where the middle of the box is, from the middle of the picture, as a part of
    /// its width and height.
    pub pan: [f32; 2],
    /// Of the strongest level, as a part of the box's usual size.
    pub height: f32,
}

impl Default for View {
    fn default() -> Self {
        View { yaw: -30.0, pitch: 32.0, zoom: 1.0, pan: [0.0; 2], height: 0.5 }
    }
}

impl View {
    pub fn sanitize(&mut self) {
        let usual = View::default();
        let within = |v: f32, [lo, hi]: [f32; 2], usual: f32| if v.is_finite() { v.clamp(lo, hi) } else { usual };
        self.yaw = if self.yaw.is_finite() { wrap(self.yaw) } else { usual.yaw };
        self.pitch = within(self.pitch, PITCH, usual.pitch);
        self.zoom = within(self.zoom, ZOOM, usual.zoom);
        self.pan = self.pan.map(|p| within(p, [-4.0, 4.0], 0.0));
        self.height = within(self.height, HEIGHT, usual.height);
    }

    /// Turn by a drag of so many points; sideways, the near side follows the pointer.
    pub fn turn(&mut self, dx: f32, dy: f32) {
        self.yaw = wrap(self.yaw - dx * 0.4);
        self.pitch = (self.pitch + dy * 0.4).clamp(PITCH[0], PITCH[1]);
    }
}

/// Degrees from -180 to 180.
fn wrap(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

/// A view fitted into a rectangle of the screen.
pub struct Camera {
    sin_cos_yaw: (f32, f32),
    sin_cos_pitch: (f32, f32),
    height: f32,
    scale: f32,
    origin: [f32; 2],
}

impl Camera {
    /// For the rectangle with these edges: left, top, width and height.
    pub fn new(view: View, [left, top, width, height]: [f32; 4]) -> Camera {
        let mut c = Camera {
            sin_cos_yaw: view.yaw.to_radians().sin_cos(),
            sin_cos_pitch: view.pitch.to_radians().sin_cos(),
            height: view.height,
            scale: 1.0,
            origin: [0.0; 2],
        };
        // As large as the box fits, with room for the labels, then as zoomed and moved.
        let corners: Vec<[f32; 2]> =
            (0..8).map(|i| c.project((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32).0).collect();
        let extent = |k: usize| {
            let all = corners.iter().map(|p| p[k]);
            (all.clone().fold(f32::MAX, f32::min), all.fold(f32::MIN, f32::max))
        };
        let (x, y) = (extent(0), extent(1));
        let fit = ((width - 110.0) / (x.1 - x.0).max(1e-3)).min((height - 56.0) / (y.1 - y.0).max(1e-3));
        c.scale = fit.max(1.0) * view.zoom;
        c.origin = [
            left + width * (0.5 + view.pan[0]) - c.scale * (x.0 + x.1) / 2.0,
            top + height * (0.5 + view.pan[1]) - c.scale * (y.0 + y.1) / 2.0,
        ];
        c
    }

    /// Where a place shows on the screen, and how near the eye it is (greater is
    /// nearer).
    pub fn project(&self, u: f32, v: f32, level: f32) -> ([f32; 2], f32) {
        let x = (u - 0.5) * SIZE[0];
        let y = (level - 0.5) * SIZE[1] * self.height;
        let z = (v - 0.5) * SIZE[2];
        let ((sy, cy), (sp, cp)) = (self.sin_cos_yaw, self.sin_cos_pitch);
        let (x1, z1) = (x * cy - z * sy, x * sy + z * cy);
        let (y2, z2) = (y * cp - z1 * sp, y * sp + z1 * cp);
        let s = self.scale * EYE / (EYE - z2);
        ([self.origin[0] + x1 * s, self.origin[1] - y2 * s], z2)
    }

    /// The point of the floor under the eye, as `u` and `v`.
    pub fn eye(&self) -> [f32; 2] {
        let ((sy, cy), (_, cp)) = (self.sin_cos_yaw, self.sin_cos_pitch);
        [EYE * cp * sy / SIZE[0] + 0.5, EYE * cp * cy / SIZE[2] + 0.5]
    }
}

/// Triangles in the order they are to be drawn.
#[derive(Default)]
pub struct Mesh {
    pub points: Vec<[f32; 2]>,
    pub colours: Vec<[u8; 3]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    fn point(&mut self, p: [f32; 2], colour: [u8; 3]) -> u32 {
        self.points.push(p);
        self.colours.push(colour);
        self.points.len() as u32 - 1
    }

    /// Of four points going round.
    fn quad(&mut self, [a, b, c, d]: [u32; 4]) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, from: [u8; 3], to: [u8; 3]) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let long = dx.hypot(dy);
        if long < 1e-3 {
            return;
        }
        let (nx, ny) = (-dy / long * width / 2.0, dx / long * width / 2.0);
        let q = [
            self.point([a[0] + nx, a[1] + ny], from),
            self.point([b[0] + nx, b[1] + ny], to),
            self.point([b[0] - nx, b[1] - ny], to),
            self.point([a[0] - nx, a[1] - ny], from),
        ];
        self.quad(q);
    }
}

/// How the surface is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Surface,
    /// The surface with lines along both axes.
    Mesh,
    /// A line for each spectrum, the nearer ones hiding those behind.
    Lines,
}

/// The levels of a waterfall: `us` places along the frequency axis, and a row of that
/// many levels for each place in `vs`, going from back to front.
pub struct Grid<'a> {
    pub columns: usize,
    pub vs: &'a [f32],
    /// 0 to 255, row after row.
    pub levels: &'a [u8],
}

impl Grid<'_> {
    /// The middle of a column.
    pub fn u(&self, column: usize) -> f32 {
        (column as f32 + 0.5) / self.columns as f32
    }

    pub fn level(&self, column: usize, row: usize) -> f32 {
        self.levels[row * self.columns + column] as f32 / 255.0
    }
}

/// What was drawn, and where each place of the grid came to be on the screen.
pub struct Drawn {
    pub mesh: Mesh,
    /// Screen position and nearness of each place, row after row.
    places: Vec<([f32; 2], f32)>,
    columns: usize,
}

impl Drawn {
    /// The nearest place of the grid shown within `reach` of a point of the screen,
    /// as column and row.
    pub fn pick(&self, [x, y]: [f32; 2], reach: f32) -> Option<(usize, usize)> {
        let away = |p: [f32; 2]| (p[0] - x).hypot(p[1] - y);
        let closest = self.places.iter().map(|p| away(p.0)).fold(f32::MAX, f32::min);
        if closest > reach {
            return None;
        }
        // Of those about as close on the screen, the one in front.
        let (i, _) = self
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| away(p.0) <= closest + 3.0)
            .max_by(|a, b| a.1.1.total_cmp(&b.1.1))?;
        Some((i % self.columns, i / self.columns))
    }

    pub fn place(&self, column: usize, row: usize) -> [f32; 2] {
        self.places[row * self.columns + column].0
    }
}

/// Indices of `count` things, those farthest from `eye` first. `at` gives where one
/// lies along the axis.
fn far_first(count: usize, eye: f32, at: impl Fn(usize) -> f32) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| (at(b) - eye).abs().total_cmp(&(at(a) - eye).abs()));
    order
}

fn dim(c: [u8; 3], by: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * by).clamp(0.0, 255.0) as u8)
}

/// Every `step`th row or column gets a line, so that there are about `most` of them.
fn every(count: usize, most: usize) -> usize {
    count.div_ceil(most).max(1)
}

/// The surface of `grid` seen through `camera`, coloured by `colour`; `background` is
/// what the area under a line is filled with.
pub fn draw(grid: &Grid, camera: &Camera, style: Style, colour: impl Fn(f32) -> [u8; 3], background: [u8; 3]) -> Drawn {
    let (columns, rows) = (grid.columns, grid.vs.len());
    let mut places = Vec::with_capacity(columns * rows);
    for (r, &v) in grid.vs.iter().enumerate() {
        for c in 0..columns {
            places.push(camera.project(grid.u(c), v, grid.level(c, r)));
        }
    }
    let mut mesh = Mesh::default();
    let at = |c: usize, r: usize| places[r * columns + c].0;
    let floor = |c: usize, r: usize| camera.project(grid.u(c), grid.vs[r], 0.0).0;
    let [eye_u, eye_v] = camera.eye();
    let row_order = far_first(rows, eye_v, |r| grid.vs[r]);
    // The spectra counted from the newest, so that a line stays with its spectrum.
    let lined = |r: usize, step: usize| (rows - 1 - r).is_multiple_of(step);

    if style == Style::Lines || rows < 2 || columns < 2 {
        let step = every(rows, 70);
        for &r in row_order.iter().filter(|&&r| lined(r, step)) {
            for c in 0..columns.saturating_sub(1) {
                let q = [floor(c, r), at(c, r), at(c + 1, r), floor(c + 1, r)].map(|p| mesh.point(p, background));
                mesh.quad(q);
            }
            for c in 0..columns.saturating_sub(1) {
                let (a, b) = (colour(grid.level(c, r)), colour(grid.level(c + 1, r)));
                // Not darker than can be seen on the background.
                let seen = |k: [u8; 3]| std::array::from_fn(|i| ((k[i] as u16 * 2 + 128) / 3) as u8);
                mesh.line(at(c, r), at(c + 1, r), 1.2, seen(a), seen(b));
            }
        }
        return Drawn { mesh, places, columns };
    }

    // Lit from above and to the left, by the slope towards the neighbours.
    let shade = |c: usize, r: usize| {
        let (cl, cr) = (c.saturating_sub(1), (c + 1).min(columns - 1));
        let (rb, rf) = (r.saturating_sub(1), (r + 1).min(rows - 1));
        let across = (grid.level(cr, r) - grid.level(cl, r)) / (grid.u(cr) - grid.u(cl)).max(1e-3) / SIZE[0];
        let deep = (grid.level(c, rf) - grid.level(c, rb)) / (grid.vs[rf] - grid.vs[rb]).abs().max(1e-3) / SIZE[2];
        let (nx, nz) = (-across * SIZE[1] * camera.height * 0.4, -deep * SIZE[1] * camera.height * 0.4);
        let long = (nx * nx + 1.0 + nz * nz).sqrt();
        let light = (nx * -0.45 + 0.8 + nz * 0.4) / long;
        0.5 + 0.6 * light.max(0.0)
    };
    for r in 0..rows {
        for c in 0..columns {
            mesh.point(at(c, r), dim(colour(grid.level(c, r)), shade(c, r)));
        }
    }
    let index = |c: usize, r: usize| (r * columns + c) as u32;
    let column_order = far_first(columns - 1, eye_u, |c| (grid.u(c) + grid.u(c + 1)) / 2.0);
    let (across, deep) = (every(columns, 40), every(rows, 40));
    for &r in &far_first(rows - 1, eye_v, |r| (grid.vs[r] + grid.vs[r + 1]) / 2.0) {
        for &c in &column_order {
            mesh.quad([index(c, r), index(c + 1, r), index(c + 1, r + 1), index(c, r + 1)]);
            if style != Style::Mesh {
                continue;
            }
            let mut edge = |a: (usize, usize), b: (usize, usize)| {
                let ink = |p: (usize, usize)| dim(colour(grid.level(p.0, p.1)), 0.45);
                mesh.line(at(a.0, a.1), at(b.0, b.1), 1.0, ink(a), ink(b));
            };
            for r in [r, r + 1] {
                if lined(r, deep) {
                    edge((c, r), (c + 1, r));
                }
            }
            for c in [c, c + 1] {
                if c % across == 0 {
                    edge((c, r), (c, r + 1));
                }
            }
        }
    }
    // The sides towards the eye, down to the floor.
    let mut side = |a: (usize, usize), b: (usize, usize)| {
        let ink = |p: (usize, usize), by: f32| dim(colour(grid.level(p.0, p.1)), by);
        let q = [
            mesh.point(floor(a.0, a.1), dim(colour(0.0), 0.6)),
            mesh.point(at(a.0, a.1), ink(a, 0.6)),
            mesh.point(at(b.0, b.1), ink(b, 0.6)),
            mesh.point(floor(b.0, b.1), dim(colour(0.0), 0.6)),
        ];
        mesh.quad(q);
    };
    let (back, front) = (grid.vs[0], grid.vs[rows - 1]);
    if eye_u < 0.0 || eye_u > 1.0 {
        let c = if eye_u < 0.0 { 0 } else { columns - 1 };
        for &r in &far_first(rows - 1, eye_v, |r| (grid.vs[r] + grid.vs[r + 1]) / 2.0) {
            side((c, r), (c, r + 1));
        }
    }
    if eye_v < back.min(front) || eye_v > back.max(front) {
        let r = if (eye_v - front).abs() < (eye_v - back).abs() { rows - 1 } else { 0 };
        for &c in &column_order {
            side((c, r), (c + 1, r));
        }
    }
    Drawn { mesh, places, columns }
}

/// Round values from `lo` to `hi`, about `most` of them: 1, 2 or 5 times a power of ten
/// apart.
pub fn ticks(lo: f64, hi: f64, most: usize) -> Vec<f64> {
    let span = hi - lo;
    if !(span > 0.0 && span.is_finite() && lo.is_finite()) {
        return Vec::new();
    }
    let rough = span / most.max(1) as f64;
    let ten = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|&s| s >= rough).unwrap_or(10.0 * ten);
    let first = (lo / step - 1e-6).ceil() as i64;
    let last = (hi / step + 1e-6).floor() as i64;
    (first..=last).map(|i| i as f64 * step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: [f32; 4] = [0.0, 0.0, 800.0, 500.0];

    fn grid() -> (Vec<f32>, Vec<u8>) {
        let vs: Vec<f32> = (0..30).map(|r| r as f32 / 29.0).collect();
        let levels = (0..30 * 50).map(|i| if i % 50 == 20 { 255 } else { 30 }).collect();
        (vs, levels)
    }

    #[test]
    fn the_box_fits_and_nearer_things_are_nearer() {
        for yaw in [-180.0, -90.0, -30.0, 0.0, 45.0, 135.0] {
            for pitch in [5.0, 32.0, 90.0] {
                let view = View { yaw, pitch, height: 1.0, ..Default::default() };
                let camera = Camera::new(view, RECT);
                for i in 0..8 {
                    let (p, _) = camera.project((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32);
                    assert!(p[0] > 0.0 && p[0] < 800.0 && p[1] > 0.0 && p[1] < 500.0, "{yaw} {pitch} {p:?}");
                }
            }
        }
        // From the front: the front edge is nearer and lower, level goes up, and
        // frequency goes right.
        let camera = Camera::new(View { yaw: 0.0, ..Default::default() }, RECT);
        let (back, front) = (camera.project(0.5, 0.0, 0.0), camera.project(0.5, 1.0, 0.0));
        assert!(front.1 > back.1 && front.0[1] > back.0[1]);
        assert!(camera.project(0.5, 0.5, 1.0).0[1] < camera.project(0.5, 0.5, 0.0).0[1]);
        assert!(camera.project(1.0, 0.5, 0.0).0[0] > camera.project(0.0, 0.5, 0.0).0[0]);
        assert!(camera.eye()[1] > 1.0 && (camera.eye()[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_surface_is_drawn_from_back_to_front_and_can_be_pointed_at() {
        let (vs, levels) = grid();
        let grid = Grid { columns: 50, vs: &vs, levels: &levels };
        for style in [Style::Surface, Style::Mesh, Style::Lines] {
            for yaw in [-30.0, 150.0] {
                let camera = Camera::new(View { yaw, ..Default::default() }, RECT);
                let d = draw(&grid, &camera, style, |l| [(l * 255.0) as u8; 3], [0; 3]);
                assert_eq!(d.mesh.points.len(), d.mesh.colours.len());
                assert!(!d.mesh.indices.is_empty());
                assert!(d.mesh.indices.iter().all(|&i| (i as usize) < d.mesh.points.len()));
                // The top of the ridge in the front-most row is found where it shows.
                let front = if yaw < 0.0 { 29 } else { 0 };
                let (c, r) = d.pick(d.place(20, front), 6.0).unwrap();
                assert_eq!((c, r), (20, front), "{style:?} {yaw}");
                assert_eq!(d.pick([-500.0, -500.0], 6.0), None);
            }
        }
        // The first cell drawn is farther from the eye than the last of the surface.
        let camera = Camera::new(View::default(), RECT);
        let d = draw(&grid, &camera, Style::Surface, |_| [9; 3], [0; 3]);
        let near = |i: u32| d.places[i as usize].1;
        let cells = 29 * 49 * 6;
        assert!(near(d.mesh.indices[0]) < near(d.mesh.indices[cells - 1]));
    }

    #[test]
    fn one_row_or_none_does_not_break_it() {
        let camera = Camera::new(View::default(), RECT);
        let one = Grid { columns: 4, vs: &[1.0], levels: &[0, 100, 200, 50] };
        assert!(!draw(&one, &camera, Style::Surface, |_| [9; 3], [0; 3]).mesh.indices.is_empty());
        let none = Grid { columns: 4, vs: &[], levels: &[] };
        assert!(draw(&none, &camera, Style::Surface, |_| [9; 3], [0; 3]).mesh.indices.is_empty());
    }

    #[test]
    fn ticks_are_round_and_views_stay_sane() {
        assert_eq!(ticks(0.0, 12_500.0, 5), [0.0, 5000.0, 10_000.0]);
        assert_eq!(ticks(-60.0, 0.0, 4), [-60.0, -40.0, -20.0, 0.0]);
        assert!(ticks(1.0, 1.0, 4).is_empty() && ticks(0.0, f64::INFINITY, 4).is_empty());
        let mut v = View { yaw: 725.0, pitch: -3.0, zoom: f32::NAN, pan: [9.0, 0.0], height: 7.0 };
        v.sanitize();
        assert_eq!(v, View { yaw: 5.0, pitch: 5.0, zoom: 1.0, pan: [4.0, 0.0], height: 1.0 });
        v.turn(-100.0, 1000.0);
        assert_eq!((v.yaw, v.pitch), (45.0, 90.0));
    }
}
