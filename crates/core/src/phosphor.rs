//! A picture as a scope with a phosphor screen draws it: the beam lights what it
//! passes, the more the slower it moves, and the light fades. For the XY view and for
//! the digital phosphor of the scope screen. Pure, tested.

/// The light on a screen.
pub struct Phosphor {
    width: usize,
    height: usize,
    glow: Vec<f32>,
}

impl Phosphor {
    pub fn new(width: usize, height: usize) -> Phosphor {
        Phosphor { width, height, glow: vec![0.0; width * height] }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    /// The light of every pixel, row by row.
    pub fn glow(&self) -> &[f32] {
        &self.glow
    }

    /// Let the light fade to this part of itself. Returns whether any is left.
    pub fn fade(&mut self, part: f32) -> bool {
        let mut left = false;
        for v in &mut self.glow {
            *v *= part;
            // Gone altogether rather than ever fainter.
            if *v < 1e-4 {
                *v = 0.0;
            } else {
                left = true;
            }
        }
        left
    }

    /// Light at a place, shared between the four pixels around it.
    pub fn light(&mut self, x: f32, y: f32, energy: f32) {
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        for (dx, dy, part) in
            [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)]
        {
            let (px, py) = (left as isize + dx, top as isize + dy);
            if (0..self.width as isize).contains(&px) && (0..self.height as isize).contains(&py) {
                self.glow[py as usize * self.width + px as usize] += energy * part;
            }
        }
    }

    /// Move the beam through these places, in pixels from the top left, spending
    /// `energy` on the way from each to the next. A place that is no number lifts it.
    pub fn trace(&mut self, places: impl IntoIterator<Item = (f32, f32)>, energy: f32) {
        let mut last: Option<(f32, f32)> = None;
        for (x, y) in places {
            if !(x.is_finite() && y.is_finite()) {
                last = None;
                continue;
            }
            if let Some((a, b)) = last {
                let far = self.width.max(self.height) as f32;
                // A stretch far off the screen is not worth walking along.
                let length = (x - a).hypot(y - b);
                if length < 8.0 * far {
                    let steps = (length.ceil() as usize).max(1);
                    for k in 0..steps {
                        let t = (k as f32 + 0.5) / steps as f32;
                        self.light(a + (x - a) * t, b + (y - b) * t, energy / steps as f32);
                    }
                }
            }
            last = Some((x, y));
        }
    }

    /// The screen as red, green and blue: from `back` to `lit` as the light grows, and
    /// towards white where it is strongest.
    pub fn picture(&self, gain: f32, back: [u8; 3], lit: [u8; 3]) -> Vec<u8> {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        self.glow
            .iter()
            .flat_map(|&v| {
                let level = 1.0 - (-v * gain).exp();
                let white = ((level - 0.75) * 2.4).clamp(0.0, 0.6);
                std::array::from_fn::<u8, 3, _>(|c| {
                    mix(mix(back[c].into(), lit[c].into(), level), 255.0, white).round() as u8
                })
            })
            .collect()
    }
}

/// How strongly a pixel with this much light shows, 0 to 1, for the digital phosphor.
/// A trace that every capture draws gets tens of units, a steep edge a thousandth of
/// one: the curve is raised so that what is rare or fast can still be seen.
pub fn level(light: f32, gain: f32) -> f32 {
    if light <= 0.0 { 0.0 } else { (1.0 - (-light * gain * 0.3).exp()).powf(0.4) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &Phosphor, x: usize, y: usize) -> f32 {
        p.glow[y * p.width + x]
    }

    #[test]
    fn a_slow_beam_is_brighter_and_light_fades() {
        let mut p = Phosphor::new(100, 100);
        // The same energy over a short way and over a long one.
        p.trace([(10.0, 10.0), (20.0, 10.0)], 1.0);
        p.trace([(10.0, 50.0), (90.0, 50.0)], 1.0);
        assert!(at(&p, 15, 10) > 5.0 * at(&p, 50, 50), "{} {}", at(&p, 15, 10), at(&p, 50, 50));
        let total: f32 = p.glow.iter().sum();
        assert!((total - 2.0).abs() < 0.02, "{total}");
        p.fade(0.5);
        assert!((p.glow.iter().sum::<f32>() - 1.0).abs() < 0.01);
        for _ in 0..30 {
            p.fade(0.5);
        }
        assert!(p.glow.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn a_wide_screen_and_how_strongly_it_shows() {
        let mut p = Phosphor::new(30, 10);
        p.trace([(25.0, 8.0), (29.0, 8.0)], 1.0);
        p.light(2.0, 20.0, 1.0);
        assert!(at(&p, 27, 8) > 0.0);
        assert!((p.glow().iter().sum::<f32>() - 1.0).abs() < 0.01);
        assert!(p.fade(0.5) && !p.fade(0.0));
        assert_eq!(level(0.0, 1.0), 0.0);
        assert!(level(1e-2, 1.0) > 0.05 && level(1.0, 1.0) > 0.5 && level(20.0, 1.0) > 0.99);
        assert!(level(1.0, 10.0) > level(1.0, 0.1));
    }

    #[test]
    fn what_leaves_the_screen_or_is_missing_draws_nothing_odd() {
        let mut p = Phosphor::new(20, 20);
        p.trace([(-50.0, 5.0), (50.0, 5.0), (f32::NAN, 0.0), (10.0, 15.0), (1e30, 0.0)], 1.0);
        assert!(at(&p, 10, 5) > 0.0 && at(&p, 10, 15) == 0.0);
        let picture = p.picture(1000.0, [0, 0, 0], [0, 200, 0]);
        assert_eq!(picture.len(), 3 * 400);
        let pixel = |x: usize, y: usize| &picture[3 * (y * 20 + x)..][..3];
        assert_eq!(pixel(10, 15), [0, 0, 0]);
        assert!(pixel(10, 5)[1] > 200 && pixel(10, 5)[0] > 100);
    }
}
