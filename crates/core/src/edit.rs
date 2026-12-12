//! Cutting stretches out of a capture, keeping only them, and putting copied ones in.
//! Pure, tested.

use crate::settings::MAX_CHANNELS;
use std::ops::Range;

use crate::acquisition::Frame;

/// A stretch copied out of a capture.
#[derive(Clone)]
pub struct Clip {
    pub dt: f64,
    pub ch: [Option<Vec<f32>>; MAX_CHANNELS],
}

impl Clip {
    pub fn len(&self) -> usize {
        self.ch.iter().flatten().map(Vec::len).max().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn length(f: &Frame) -> usize {
    f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0)
}

pub fn copy(f: &Frame, r: Range<usize>) -> Clip {
    let part = |d: &Vec<f32>| d[r.start.min(d.len())..r.end.min(d.len())].to_vec();
    Clip { dt: f.dt, ch: f.ch.each_ref().map(|d| d.as_ref().map(part)) }
}

/// The capture with its channels changed by `change`. What was kept of them as sampled
/// no longer fits and goes.
fn changed(f: &Frame, change: impl Fn(usize, &[f32]) -> Vec<f32>) -> Result<Frame, String> {
    let mut out = f.clone();
    out.ch = std::array::from_fn(|c| f.ch[c].as_ref().map(|d| change(c, d)));
    out.unprocessed = Default::default();
    // A frequency counted on the whole record says nothing of the edited one.
    out.hw_freq = Default::default();
    if length(&out) < 2 {
        return Err("nothing would be left of the capture".into());
    }
    Ok(out)
}

/// Without the stretch: what followed it moves up.
pub fn delete(f: &Frame, r: Range<usize>) -> Result<Frame, String> {
    if r.is_empty() {
        return Err("there is nothing between the cursors".into());
    }
    changed(f, |_, d| {
        let mut out = d.to_vec();
        out.drain(r.start.min(d.len())..r.end.min(d.len()));
        out
    })
}

/// Only the stretch, each of its samples at the time it had.
pub fn keep(f: &Frame, r: Range<usize>) -> Result<Frame, String> {
    let mut out = changed(f, |_, d| d[r.start.min(d.len())..r.end.min(d.len())].to_vec())?;
    out.t0 = f.t0 + r.start as f64 * f.dt;
    Ok(out)
}

/// With the clip put in before sample `at`.
pub fn insert(f: &Frame, at: usize, clip: &Clip) -> Result<Frame, String> {
    if (clip.dt / f.dt - 1.0).abs() > 1e-6 {
        return Err("the copy was sampled at another rate".into());
    }
    if clip.is_empty() {
        return Err("nothing has been copied".into());
    }
    if f.ch.iter().zip(&clip.ch).any(|(d, c)| d.is_some() && c.is_none()) {
        return Err("the copy lacks a channel of this capture".into());
    }
    changed(f, |c, d| {
        let at = at.min(d.len());
        let mut out = d.to_vec();
        out.splice(at..at, clip.ch[c].iter().flatten().copied());
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::frame;

    #[test]
    fn stretches_are_deleted_kept_and_put_back() {
        let data: Vec<f32> = (0..10).map(|i| i as f32).collect();
        let mut f = frame(Default::default(), [Some(data.clone()), Some(data.iter().map(|v| -v).collect())]);
        (f.t0, f.dt) = (-1.0, 0.5);
        let clip = copy(&f, 2..5);
        assert_eq!(clip.ch[0].as_deref(), Some(&[2.0, 3.0, 4.0][..]));
        let cut = delete(&f, 2..5).unwrap();
        assert_eq!(cut.ch[0].as_deref(), Some(&[0.0, 1.0, 5.0, 6.0, 7.0, 8.0, 9.0][..]));
        assert_eq!(cut.t0, -1.0);
        let back = insert(&cut, 2, &clip).unwrap();
        assert_eq!((back.ch[0].clone(), back.ch[1].clone()), (f.ch[0].clone(), f.ch[1].clone()));
        let kept = keep(&f, 4..8).unwrap();
        assert_eq!(kept.ch[1].as_deref(), Some(&[-4.0, -5.0, -6.0, -7.0][..]));
        assert_eq!(kept.t0, 1.0);
        // At the end, and beyond it.
        assert_eq!(insert(&f, 100, &clip).unwrap().ch[0].as_ref().unwrap().len(), 13);
        assert!(delete(&f, 3..3).is_err() && delete(&f, 0..10).is_err() && keep(&f, 5..6).is_err());
        let mut other = clip.clone();
        other.dt = 0.1;
        assert!(insert(&f, 0, &other).is_err());
        other = clip.clone();
        other.ch[1] = None;
        assert!(insert(&f, 0, &other).is_err());
    }
}
