//! Streaming: roll mode hands out the newest samples all the time, and each block is
//! joined to the one before it.

/// The fastest sample rate offered: a block of 5100 samples then lasts 51 ms, which
/// the computer has to fetch it in.
pub const MOST_RATE: f64 = 100e3;
/// The scope's memory while streaming; the header's cursor counts samples modulo it.
pub const MEMORY: usize = 5120;
/// The cursor counts in eights: the true number of new samples is this near.
const SLACK: usize = 8;
/// Samples at the start of a block that are never used.
const SKIP: usize = 40;
/// The scope goes on writing while a block is fetched, over its oldest samples: those
/// of CH2, fetched after CH1, were overwritten for 7 ms (measured at 100 kS/s). This
/// long, in seconds, is left out on top.
const OVERWRITTEN: f64 = 0.014;

/// For this long after the scope is set up, in seconds, what it counts was not all
/// written then (13 samples of it seen at 1 kS/s).
const UNSETTLED: f64 = 0.04;

/// Samples a stream at `rate` begins with that are no good: the first ones counted
/// after the settings are sent are older ones (`ROLL_LAG`), and some after them were
/// never written.
pub fn unsettled(rate: f64) -> usize {
    super::ROLL_LAG as usize + (UNSETTLED * rate).ceil() as usize
}

/// Samples at the start of a block that are no good at this rate.
fn spoiled(rate: f64) -> usize {
    SKIP + (rate * OVERWRITTEN).ceil() as usize
}
/// Fewest samples two blocks must share to be joined.
const LEAST_OVERLAP: usize = 100;

/// What a block adds to those before it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    /// So many samples at the end of the block are new.
    pub new: usize,
    /// Samples missing before them, as near as the time says.
    pub lost: u64,
    /// The block does not join the one before.
    pub gap: bool,
}

/// Finds where each block continues the one before. The cursor says so to within a
/// few samples; the samples both blocks hold say exactly.
pub struct Stitcher {
    rate: f64,
    last: Option<Last>,
}

/// The block before: its cursor, its samples and the time it was fetched.
struct Last {
    cursor: u16,
    samples: [Option<Vec<i8>>; 2],
    at: f64,
}

impl Stitcher {
    pub fn new(rate: f64) -> Stitcher {
        Stitcher { rate, last: None }
    }

    /// Take the next blocks, one per channel that is on and all of one length, with
    /// the cursor of their header and the time in seconds they were fetched. `None`
    /// for the first, which only says where to go on from.
    pub fn push(&mut self, cursor: u16, blocks: [Option<&[i8]>; 2], at: f64) -> Option<Piece> {
        let len = blocks.iter().flatten().map(|b| b.len()).min()?;
        let owned = blocks.map(|b| b.map(<[i8]>::to_vec));
        let Last { cursor: before, samples: old, at: then } = self.last.replace(Last { cursor, samples: owned, at })?;
        // The time says how often the cursor has gone round.
        let expected = (at - then) * self.rate;
        let coarse = (cursor as usize % MEMORY + MEMORY - before as usize % MEMORY) % MEMORY;
        let rounds = ((expected - coarse as f64) / MEMORY as f64).round().max(0.0);
        let counted = coarse + rounds as usize * MEMORY;
        let skip = spoiled(self.rate);
        let most = len.saturating_sub(skip + LEAST_OVERLAP);
        if counted <= most + SLACK {
            let joins = |k: usize| {
                blocks.iter().zip(&old).all(|(new, old)| match (new, old) {
                    (Some(new), Some(old)) => old.len() >= len && new[skip..len - k] == old[skip + k..len],
                    (None, None) => true,
                    _ => false,
                })
            };
            // In a steady signal every shift fits: then the cursor's count stands.
            let near = (counted.saturating_sub(SLACK)..=(counted + SLACK).min(most))
                .filter(|&k| joins(k))
                .min_by_key(|&k| k.abs_diff(counted));
            if let Some(new) = near {
                return Some(Piece { new, lost: 0, gap: false });
            }
        }
        let new = counted.min(len.saturating_sub(skip));
        Some(Piece { new, lost: (counted - new) as u64, gap: true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A signal that never repeats within a block, or one that never changes.
    fn signal(i: usize, steady: bool) -> i8 {
        if steady { 7 } else { (((i * 7919) ^ (i >> 5)) % 200) as i8 }
    }

    /// Fetch blocks at these sample numbers, as the scope gives them, and join them.
    fn join(takes: &[usize], steady: bool) -> (Vec<Piece>, Vec<i8>) {
        let rate = 100e3;
        let mut s = Stitcher::new(rate);
        let (mut pieces, mut out) = (Vec::new(), Vec::new());
        for &end in takes {
            let mut block: Vec<i8> = (end - 5100..end).map(|i| signal(i, steady)).collect();
            // The oldest samples have been written over meanwhile.
            if !steady {
                block[..720].fill(-1);
            }
            let cursor = ((end / 8 * 8) % MEMORY) as u16;
            if let Some(p) = s.push(cursor, [Some(&block), None], end as f64 / rate) {
                out.extend_from_slice(&block[block.len() - p.new..]);
                pieces.push(p);
            }
        }
        (pieces, out)
    }

    #[test]
    fn blocks_join_to_the_sample() {
        let takes = [10_000, 11_003, 11_010, 13_999, 17_000, 17_001, 20_400, 20_400, 23_555];
        let (pieces, out) = join(&takes, false);
        assert!(pieces.iter().all(|p| !p.gap), "{pieces:?}");
        let want: Vec<i8> = (10_000..23_555).map(|i| signal(i, false)).collect();
        assert_eq!(out, want);
    }

    #[test]
    fn a_steady_signal_keeps_the_cursor_s_count() {
        let takes: Vec<usize> = (0..200).map(|k| 10_000 + k * 1237).collect();
        let (pieces, out) = join(&takes, true);
        assert!(pieces.iter().all(|p| !p.gap));
        // No drift: off by no more than the cursor's eights.
        assert!(out.len().abs_diff(takes[199] - takes[0]) < 8, "{}", out.len());
    }

    #[test]
    fn a_late_fetch_is_a_gap_with_its_length() {
        // 12 000 samples later, more than two times round the cursor.
        let (pieces, _) = join(&[10_000, 11_000, 23_000, 24_000], false);
        let most = 5100 - spoiled(100e3);
        assert_eq!(pieces.iter().map(|p| p.gap).collect::<Vec<_>>(), [false, true, false]);
        let p = pieces[1];
        assert_eq!(p.new, most);
        assert!((p.new as u64 + p.lost).abs_diff(12_000) < 8, "{p:?}");
        // Samples that do not fit are a gap too.
        let mut s = Stitcher::new(100e3);
        let a: Vec<i8> = (0..5100).map(|i| signal(i, false)).collect();
        let b: Vec<i8> = (0..5100).map(|i| signal(i + 77_777, false)).collect();
        assert!(s.push(0, [Some(&a), None], 0.0).is_none());
        assert!(s.push(1000, [Some(&b), None], 0.01).unwrap().gap);
    }

    #[test]
    fn both_channels_have_to_fit() {
        let block =
            |end: usize, offset: usize| -> Vec<i8> { (end - 5100..end).map(|i| signal(i + offset, false)).collect() };
        let mut s = Stitcher::new(100e3);
        // CH1 steady, so that only CH2 says where it goes on.
        let flat = vec![0i8; 5100];
        s.push(0, [Some(&flat), Some(&block(10_000, 0))], 0.1);
        let p = s.push(1000, [Some(&flat), Some(&block(11_003, 0))], 0.11003).unwrap();
        assert_eq!(p, Piece { new: 1003, lost: 0, gap: false });
    }
}
