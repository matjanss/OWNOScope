//! The split scope view: how the screen is shared out between the traces.
//!
//! Every pane is the whole screen drawn smaller: it has all the divisions, one volts
//! per division as unsplit, and the same time span.

use crate::settings::MAX_CHANNELS;
use egui::{Rect, pos2};
use serde::{Deserialize, Serialize};

use crate::settings::VDIVS;

/// Room between two panes, in points.
const GAP: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Split {
    #[default]
    Off,
    /// One above the other.
    Stacked,
    SideBySide,
}

impl Split {
    pub const ALL: [Split; 3] = [Split::Off, Split::Stacked, Split::SideBySide];

    pub fn label(self) -> &'static str {
        match self {
            Split::Off => "Off",
            Split::Stacked => "Stacked",
            Split::SideBySide => "Side by side",
        }
    }
}

/// Where the math trace goes on a split screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum MathPane {
    #[default]
    Own,
    Ch1,
    Ch2,
    Ch3,
    Ch4,
}

impl MathPane {
    pub const ALL: [MathPane; 5] = [MathPane::Own, MathPane::Ch1, MathPane::Ch2, MathPane::Ch3, MathPane::Ch4];

    /// The channel this puts the math trace with.
    pub fn channel(self) -> Option<usize> {
        match self {
            MathPane::Own => None,
            MathPane::Ch1 => Some(0),
            MathPane::Ch2 => Some(1),
            MathPane::Ch3 => Some(2),
            MathPane::Ch4 => Some(3),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MathPane::Own => "Own pane",
            MathPane::Ch1 => "With CH1",
            MathPane::Ch2 => "With CH2",
            MathPane::Ch3 => "With CH3",
            MathPane::Ch4 => "With CH4",
        }
    }
}

/// One part of the screen with a grid of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Pane {
    pub plot: Rect,
    /// The channels whose traces and markers it holds.
    pub ch: [bool; MAX_CHANNELS],
    pub math: bool,
}

impl Pane {
    /// The screen that is not split.
    pub fn whole(plot: Rect) -> Pane {
        Pane { plot, ch: [true; MAX_CHANNELS], math: true }
    }

    /// Height of one division.
    pub fn div_h(&self) -> f32 {
        self.plot.height() / VDIVS as f32
    }
}

/// The panes of a screen: one for each channel that is on, and one for the math trace
/// unless it goes with a channel. With fewer than two traces to part, the whole screen.
pub(super) fn layout(plot: Rect, split: Split, math_pane: MathPane, on: [bool; MAX_CHANNELS], math: bool) -> Vec<Pane> {
    let mut held: Vec<([bool; MAX_CHANNELS], bool)> =
        (0..MAX_CHANNELS).filter(|&c| on[c]).map(|c| (std::array::from_fn(|k| k == c), false)).collect();
    if math {
        let with = math_pane.channel().and_then(|c| held.iter().position(|(ch, _)| ch[c]));
        match with {
            Some(k) => held[k].1 = true,
            None => held.push(([false; MAX_CHANNELS], true)),
        }
    }
    if split == Split::Off || held.len() < 2 {
        return vec![Pane::whole(plot)];
    }
    let n = held.len() as f32;
    let stacked = split == Split::Stacked;
    let length = if stacked { plot.height() } else { plot.width() };
    let each = (length - GAP * (n - 1.0)) / n;
    held.into_iter()
        .enumerate()
        .map(|(k, (ch, math))| {
            let from = k as f32 * (each + GAP);
            let part = if stacked {
                let top = plot.top() + from;
                Rect::from_min_max(pos2(plot.left(), top), pos2(plot.right(), top + each))
            } else {
                let left = plot.left() + from;
                Rect::from_min_max(pos2(left, plot.top()), pos2(left + each, plot.bottom()))
            };
            Pane { plot: part, ch, math }
        })
        .collect()
}

/// The pane that holds channel `c`, or the first one.
pub(super) fn of_channel(panes: &[Pane], c: usize) -> usize {
    panes.iter().position(|p| p.ch[c.min(MAX_CHANNELS - 1)]).unwrap_or(0)
}

/// The pane that holds the math trace, or the first one.
pub(super) fn of_math(panes: &[Pane]) -> usize {
    panes.iter().position(|p| p.math).unwrap_or(0)
}

/// The pane at a point, or the nearest one.
pub(super) fn at(panes: &[Pane], p: egui::Pos2) -> usize {
    let far = |k: &usize| panes[*k].plot.distance_sq_to_pos(p);
    (0..panes.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Rect {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 400.0))
    }

    #[test]
    fn each_channel_gets_a_pane_of_the_same_size() {
        let p = layout(screen(), Split::Stacked, MathPane::Own, [true, true, false, false], false);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0].ch, p[1].ch), ([true, false, false, false], [false, true, false, false]));
        assert_eq!((p[0].plot.height(), p[1].plot.height()), (198.0, 198.0));
        assert_eq!((p[0].plot.top(), p[1].plot.bottom()), (0.0, 400.0));
        let p = layout(screen(), Split::SideBySide, MathPane::Own, [true, true, false, false], false);
        assert_eq!((p[0].plot.width(), p[1].plot.left()), (498.0, 502.0));
        assert_eq!(p[0].plot.height(), 400.0);
    }

    #[test]
    fn the_math_trace_goes_where_it_is_told() {
        let p = layout(screen(), Split::Stacked, MathPane::Own, [true, true, false, false], true);
        assert_eq!(p.len(), 3);
        assert_eq!((p[2].ch, p[2].math), ([false; MAX_CHANNELS], true));
        let p = layout(screen(), Split::Stacked, MathPane::Ch2, [true, true, false, false], true);
        assert_eq!((p.len(), p[0].math, p[1].math), (2, false, true));
        assert_eq!(of_math(&p), 1);
        // The channel it should go with is off.
        let p = layout(screen(), Split::Stacked, MathPane::Ch2, [true, false, false, false], true);
        assert_eq!((p.len(), p[1].ch, p[1].math), (2, [false; MAX_CHANNELS], true));
    }

    #[test]
    fn one_trace_or_no_split_gives_the_whole_screen() {
        for p in [
            layout(screen(), Split::Off, MathPane::Own, [true, true, false, false], true),
            layout(screen(), Split::Stacked, MathPane::Own, [true, false, false, false], false),
            layout(screen(), Split::Stacked, MathPane::Own, [false; MAX_CHANNELS], false),
            layout(screen(), Split::SideBySide, MathPane::Ch1, [true, false, false, false], true),
        ] {
            assert_eq!(p, vec![Pane::whole(screen())]);
        }
    }

    #[test]
    fn points_and_traces_find_their_pane() {
        let p = layout(screen(), Split::Stacked, MathPane::Own, [true, true, false, false], false);
        assert_eq!((at(&p, pos2(5.0, 10.0)), at(&p, pos2(5.0, 390.0))), (0, 1));
        // In the gap and beyond the screen: the nearest.
        assert_eq!((at(&p, pos2(5.0, 201.0)), at(&p, pos2(5.0, 900.0))), (1, 1));
        assert_eq!((of_channel(&p, 1), of_channel(&p, 0), of_math(&p)), (1, 0, 0));
    }

    #[test]
    fn four_channels_get_four_panes_and_the_math_goes_with_any_of_them() {
        let p = layout(screen(), Split::Stacked, MathPane::Own, [true; MAX_CHANNELS], false);
        assert_eq!(p.len(), 4);
        assert!(p.iter().enumerate().all(|(k, pane)| pane.ch.iter().enumerate().all(|(c, &on)| on == (c == k))));
        assert_eq!((of_channel(&p, 2), of_channel(&p, 3)), (2, 3));
        let p = layout(screen(), Split::SideBySide, MathPane::Ch4, [true; MAX_CHANNELS], true);
        assert_eq!((p.len(), p[3].math, p[0].math), (4, true, false));
        // CH3 off: three panes, in order.
        let p = layout(screen(), Split::Stacked, MathPane::Own, [true, true, false, true], false);
        assert_eq!((p.len(), of_channel(&p, 3)), (3, 2));
    }
}
