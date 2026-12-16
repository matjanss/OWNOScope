//! What the spectrum view and the frequency list need of the capture on screen,
//! worked out once for each capture rather than for each picture of it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::acquisition::Frame;
use crate::settings::MathOp;
use crate::spectrum::{Spectrum, TraceMode, Window, Zoomed};

/// The spectra kept between frames, and the one held over many captures.
#[derive(Default)]
pub(super) struct State {
    /// The spectrum over many captures, and the number of the last one in it.
    pub(super) hold: crate::spectrum::Hold,
    pub(super) cache: SpectrumCache,
    pub(super) held_up_to: u64,
    /// The channel the held spectrum is of.
    pub(super) held_source: (usize, Option<MathOp>),
}

/// What a kept result was worked out from. Anything else, and it is worked out again.
#[derive(Clone)]
pub(super) struct Of {
    /// Held on to, so that no other capture can come to lie at the same address.
    pub frame: Arc<Frame>,
    pub source: usize,
    /// The math operation, when `source` is the math trace.
    pub math: Option<MathOp>,
    pub window: Window,
    /// The stretch between the cursors, when only that is transformed.
    pub gate: Option<(f64, f64)>,
}

impl Of {
    fn same(&self, other: &Of) -> bool {
        Arc::ptr_eq(&self.frame, &other.frame)
            && (self.source, self.math, self.window, self.gate) == (other.source, other.math, other.window, other.gate)
    }
}

/// The span and number of places of a spectrum in finer steps.
type Narrow = (u64, u64, usize);
/// The spectrum held over captures, by its mode and how many it holds.
type Held = ((TraceMode, u64), Option<Arc<Spectrum>>);

#[derive(Default)]
struct Kept {
    of: Option<Of>,
    live: Option<Option<Arc<Spectrum>>>,
    phases: HashMap<u64, Option<f64>>,
    quality: Option<Option<String>>,
    zoom: Option<(Narrow, Option<Arc<Zoomed>>)>,
    held: Option<Held>,
}

#[derive(Default)]
pub(super) struct SpectrumCache(RefCell<Kept>);

impl SpectrumCache {
    /// What is kept, emptied first if it was worked out from something else.
    fn of(&self, of: &Of) -> std::cell::RefMut<'_, Kept> {
        let mut kept = self.0.borrow_mut();
        if !kept.of.as_ref().is_some_and(|k| k.same(of)) {
            let held = kept.held.take();
            *kept = Kept { of: Some(of.clone()), held, ..Default::default() };
        }
        kept
    }

    // None of these holds the cache while `work` runs, so that it may use another.

    pub fn live(&self, of: &Of, work: impl FnOnce() -> Option<Spectrum>) -> Option<Arc<Spectrum>> {
        if let Some(live) = &self.of(of).live {
            return live.clone();
        }
        let live = work().map(Arc::new);
        self.of(of).live = Some(live.clone());
        live
    }

    pub fn phase(&self, of: &Of, hz: f64, work: impl FnOnce() -> Option<f64>) -> Option<f64> {
        if let Some(&phase) = self.of(of).phases.get(&hz.to_bits()) {
            return phase;
        }
        let phase = work();
        let mut kept = self.of(of);
        // A marker dragged about asks for ever more of them.
        if kept.phases.len() > 256 {
            kept.phases.clear();
        }
        kept.phases.insert(hz.to_bits(), phase);
        phase
    }

    pub fn quality(&self, of: &Of, work: impl FnOnce() -> Option<String>) -> Option<String> {
        if let Some(quality) = &self.of(of).quality {
            return quality.clone();
        }
        let quality = work();
        self.of(of).quality = Some(quality.clone());
        quality
    }

    pub fn zoom(&self, of: &Of, span: Narrow, work: impl FnOnce() -> Option<Zoomed>) -> Option<Arc<Zoomed>> {
        if let Some((_, zoom)) = self.of(of).zoom.as_ref().filter(|z| z.0 == span) {
            return zoom.clone();
        }
        let zoom = work().map(Arc::new);
        self.of(of).zoom = Some((span, zoom.clone()));
        zoom
    }

    pub fn held(&self, key: (TraceMode, u64), work: impl FnOnce() -> Option<Spectrum>) -> Option<Arc<Spectrum>> {
        if let Some((_, held)) = self.0.borrow().held.as_ref().filter(|h| h.0 == key) {
            return held.clone();
        }
        let held = work().map(Arc::new);
        self.0.borrow_mut().held = Some((key, held.clone()));
        held
    }

    /// Forget the held spectrum: after clearing it, the same count means other captures.
    pub fn forget_held(&self) {
        self.0.borrow_mut().held = None;
    }
}
