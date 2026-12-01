//! A one-wire half-duplex link seen from both its ends: with a resistor in the line (or
//! two diodes against each other) between the ends, and a channel on each, the end
//! that pulls the line low is the one that goes lowest.

use super::{Logic, Threshold, digitize};

/// How much lower the sending end must be than the other, as a part of the swing, for
/// a stretch to be given to it.
const LEAST_DROP: f32 = 0.02;

#[derive(Debug)]
pub struct Split {
    /// What each end sends: low only where that end held the line.
    pub ends: [Logic; 2],
    /// Stretches of a low line that neither end held clearly lower.
    pub unclear: usize,
}

/// Tell apart what the ends `a` and `b` send. `threshold` says when the line counts as
/// low, judged on the lower of the two.
pub fn split(a: &[f32], b: &[f32], threshold: &Threshold, min_swing: f64) -> Result<Split, &'static str> {
    let n = a.len().min(b.len());
    let lower: Vec<f32> = a[..n].iter().zip(&b[..n]).map(|(&a, &b)| a.min(b)).collect();
    let line = digitize(&lower, threshold, min_swing).ok_or("no signal")?;
    let (lo, hi) = lower.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let least = LEAST_DROP * (hi - lo);
    let mut ends = [vec![true; n], vec![true; n]];
    let mut unclear = 0;
    let mut i = 0;
    while i < n {
        if line.levels[i] {
            i += 1;
            continue;
        }
        let end = (i..n).find(|&k| line.levels[k]).unwrap_or(n);
        // Without the first and last sample, which may lie on an edge.
        let inner = if end - i > 2 { i + 1..end - 1 } else { i..end };
        let count = inner.len() as f32;
        let difference: f32 = inner.map(|k| a[k] - b[k]).sum::<f32>() / count;
        if difference < -least {
            ends[0][i..end].fill(false);
        } else if difference > least {
            ends[1][i..end].fill(false);
        } else {
            unclear += 1;
        }
        i = end;
    }
    let (level, hysteresis) = (line.level, line.hysteresis);
    Ok(Split { ends: ends.map(|levels| Logic { levels, level, hysteresis }), unclear })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{UartSettings, decode_uart};

    const DT: f64 = 1e-5;

    /// 8N1 at 10 samples a bit, onto `line` from sample `at`.
    fn send(line: &mut [bool], at: usize, byte: u8) {
        let bits = (0..10).map(|k| match k {
            0 => false,
            9 => true,
            k => byte >> (k - 1) & 1 == 1,
        });
        for (k, bit) in bits.enumerate() {
            line[at + 10 * k..at + 10 * (k + 1)].fill(bit);
        }
    }

    /// The two ends of a 5 V line: the sender at 0 V, the other `drop` above it.
    fn wire(drop: f32) -> [Vec<f32>; 2] {
        let mut sent = [vec![true; 800], vec![true; 800]];
        send(&mut sent[0], 50, 0x33);
        send(&mut sent[1], 200, 0x55);
        // Straight after the other end, with only the stop bit between.
        send(&mut sent[0], 300, 0xf1);
        let volts = |me: usize| {
            (0..800)
                .map(|i| match (sent[me][i], sent[1 - me][i]) {
                    (false, _) => 0.05,
                    (true, false) => 0.05 + drop,
                    (true, true) => 5.0,
                })
                .collect()
        };
        [volts(0), volts(1)]
    }

    #[test]
    fn each_end_gets_what_it_sent() {
        for drop in [0.3, 0.7, 1.2] {
            let [a, b] = wire(drop);
            let split = split(&a, &b, &Default::default(), 0.1).unwrap();
            assert_eq!(split.unclear, 0, "{drop}");
            let read = |end: usize| {
                let cfg = UartSettings { baud: 10_000, ..Default::default() };
                let d = decode_uart(&split.ends[end], 0.0, DT, &cfg).unwrap();
                d.characters.iter().map(|c| c.value).collect::<Vec<_>>()
            };
            assert_eq!(read(0), [0x33, 0xf1], "{drop}");
            assert_eq!(read(1), [0x55], "{drop}");
        }
    }

    #[test]
    fn ends_that_look_alike_are_said_to_be_unclear() {
        // No resistor: both channels on the same wire.
        let [a, _] = wire(0.5);
        let split = split(&a, &a, &Default::default(), 0.1).unwrap();
        assert!(split.unclear > 0);
        assert!(split.ends.iter().all(|e| e.levels.iter().all(|&l| l)));
        assert!(super::split(&[2.0; 100], &[2.0; 100], &Default::default(), 0.1).is_err());
    }
}
