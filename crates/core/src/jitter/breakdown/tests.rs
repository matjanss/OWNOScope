use super::*;

/// As the scope at 100 MS/s: 5000 samples.
const DT: f64 = 10e-9;
const N: usize = 5000;
const CLOCK: Signal = Signal::Clock { duty: 0.5 };

struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn gauss(&mut self) -> f64 {
        (-2.0 * (1.0 - self.next()).ln()).sqrt() * (TAU * self.next()).cos()
    }
}

/// 3 V samples that change at each of `edges` (in turn up and down), taking `rise`.
fn sampled(edges: &[f64], rise: f64) -> Vec<f32> {
    let mut at = 0;
    (0..N)
        .map(|i| {
            let t = i as f64 * DT;
            while at < edges.len() && t > edges[at] + rise / 2.0 {
                at += 1;
            }
            let mut v = (at % 2) as f64;
            if at < edges.len() && t > edges[at] - rise / 2.0 {
                let part = (t - edges[at]) / rise + 0.5;
                v += if at.is_multiple_of(2) { part } else { -part };
            }
            (3.0 * v) as f32
        })
        .collect()
}

/// Captures of a clock of `period`, each starting anywhere in it. `moved` gives how far
/// an edge is from its place, from its time and whether it rises.
fn clocked(
    captures: usize,
    period: f64,
    rise: f64,
    random: &mut Random,
    mut moved: impl FnMut(f64, bool, &mut Random) -> f64,
) -> Breakdown {
    let mut b = Breakdown::default();
    let mut begin = 0.0;
    for _ in 0..captures {
        begin += random.next() * 1e-3;
        let phase = random.next() * period;
        let edges: Vec<f64> = (0..)
            .map(|k| (phase + k as f64 * period / 2.0, k % 2 == 0))
            .take_while(|e| e.0 < N as f64 * DT - period / 2.0)
            .map(|(t, rising)| t + moved(begin + t, rising, random))
            .collect();
        b.add(&sampled(&edges, rise), 0.0, DT, CLOCK, 0.1).unwrap();
    }
    b
}

/// 713 ns, 140 edges in a record, with edges of 40 ns.
const PERIOD: f64 = 713e-9;
const RISE: f64 = 40e-9;

#[test]
fn random_jitter_is_called_random_and_nothing_else() {
    for seed in 1..=12 {
        let b = clocked(40, PERIOD, RISE, &mut Random(seed), |_, _, r| 5e-9 * r.gauss());
        let p = b.parts().unwrap();
        assert!(p.tones.iter().all(|t| t.from_sampling), "seed {seed}: {p:?}");
        assert!(!p.distortion_found, "seed {seed}: {p:?}");
        assert!((p.rest - 5e-9).abs() < 0.4e-9, "seed {seed}: {p:?}");
        assert!(p.placed_to.is_none(), "seed {seed}: {p:?}");
        assert_eq!(p.verdict, Verdict::Random, "seed {seed}: {p:?}");
    }
}

#[test]
fn a_tone_is_found_with_its_size() {
    let (hz, half) = (330e3, 20e-9);
    let b = clocked(30, PERIOD, RISE, &mut Random(3), |t, _, r| half * (TAU * hz * t).sin() + 3e-9 * r.gauss());
    let p = b.parts().unwrap();
    let tone = p.tones.first().expect("a tone");
    assert!(!tone.from_sampling && (tone.hz - hz).abs() < 10e3, "{p:?}");
    assert!((tone.peak_to_peak - 2.0 * half).abs() < 4e-9, "{p:?}");
    assert_eq!(p.tones.len(), 1, "{p:?}");
    assert!((p.rest - 3e-9).abs() < 0.8e-9, "{p:?}");
    assert!(matches!(p.verdict, Verdict::Periodic(at) if (at - hz).abs() < 10e3), "{p:?}");
}

#[test]
fn a_duty_error_is_not_taken_for_jitter() {
    // Falling edges 30 ns late.
    let b =
        clocked(30, PERIOD, RISE, &mut Random(5), |_, rising, r| (if rising { 0.0 } else { 30e-9 }) + 2e-9 * r.gauss());
    let p = b.parts().unwrap();
    assert!(p.distortion_found && (p.distortion - 30e-9).abs() < 1e-9, "{p:?}");
    assert!((p.duty.unwrap() - (0.5 + 30e-9 / PERIOD)).abs() < 0.002, "{p:?}");
    assert!((p.rest - 2e-9).abs() < 0.5e-9, "{p:?}");
    assert_eq!(p.verdict, Verdict::Duty, "{p:?}");
}

#[test]
fn the_intended_duty_is_what_distortion_is_measured_from() {
    // High for a fifth of each period.
    let mut random = Random(9);
    let mut found = [0.0; 2];
    for (found, duty) in found.iter_mut().zip([0.2, 0.5]) {
        let mut b = Breakdown::default();
        for _ in 0..10 {
            let phase = random.next() * PERIOD;
            let edges: Vec<f64> = (0..60)
                .flat_map(|k| {
                    let up = phase + k as f64 * PERIOD;
                    [up, up + 0.2 * PERIOD]
                })
                .collect();
            b.add(&sampled(&edges, RISE), 0.0, DT, Signal::Clock { duty }, 0.1).unwrap();
        }
        *found = b.parts().unwrap().distortion;
    }
    assert!(found[0].abs() < 2e-9, "{found:?}");
    assert!((found[1] + 0.3 * PERIOD).abs() < 2e-9, "{found:?}");
}

/// Edges faster than the sample spacing are placed to a sample at best, and the error
/// goes round with the signal's period: none of that may be claimed.
#[test]
fn sampling_alone_gives_no_tone() {
    for period in [712.3e-9, 713e-9, 405e-9, 1.0004e-6, 800e-9] {
        let b = clocked(40, period, 1e-9, &mut Random(11), |_, _, _| 0.0);
        let p = b.parts().unwrap();
        assert!(p.tones.iter().all(|t| t.from_sampling), "{period}: {:?}", p.tones);
        assert!(!matches!(p.verdict, Verdict::Periodic(_) | Verdict::Duty), "{period}: {p:?}");
        assert!(p.rest < DT, "{period}: {p:?}");
        assert!(p.placed_to.is_some(), "{period}: {p:?}");
    }
}

#[test]
fn little_is_claimed_from_little() {
    let b = clocked(3, PERIOD, RISE, &mut Random(2), |_, _, _| 0.0);
    let p = b.parts().unwrap();
    assert_eq!(p.verdict, Verdict::Collecting);
    assert!(p.tones.is_empty() && !p.distortion_found && p.pattern.is_none());
    let mut few = Breakdown::default();
    let edges = [5e-6, 10e-6, 15e-6, 20e-6];
    assert_eq!(few.add(&sampled(&edges, RISE), 0.0, DT, CLOCK, 0.1), Err(FEW_EDGES));
    assert_eq!(few.add(&[0.0; N], 0.0, DT, CLOCK, 0.1), Err(NO_SIGNAL));
    assert!(few.parts().is_none());
}

#[test]
fn random_is_not_claimed_without_having_looked_for_tones() {
    // Twelve edges a capture: too few for a spectrum.
    let b = clocked(100, 8e-6, RISE, &mut Random(6), |_, _, r| 20e-9 * r.gauss());
    let p = b.parts().unwrap();
    assert!(p.tone_range.is_none() && p.edges >= SHAPE_VALUES, "{p:?}");
    assert_eq!(p.verdict, Verdict::CannotTell, "{p:?}");
    let few = clocked(10, 8e-6, RISE, &mut Random(6), |_, _, r| 20e-9 * r.gauss()).parts().unwrap();
    assert_eq!(few.verdict, Verdict::Collecting, "{few:?}");
}

#[test]
fn a_scatter_that_is_no_part_is_called_unexplained() {
    // Every edge is early or late by 20 ns by chance: no tone, no pattern.
    let b = clocked(40, PERIOD, RISE, &mut Random(21), |_, _, r| if r.next() < 0.5 { 20e-9 } else { -20e-9 });
    let p = b.parts().unwrap();
    assert_eq!(p.verdict, Verdict::Unexplained, "{p:?}");
}

/// Random bits of 200 ns. Edges after a single bit come `late`, and high pulses are
/// `wider` than whole bits.
fn bits(late: f64, wider: f64, random: &mut Random) -> Breakdown {
    const BIT: f64 = 200e-9;
    let mut b = Breakdown::default();
    for _ in 0..40 {
        let phase = random.next() * BIT;
        let mut edges = Vec::new();
        let (mut level, mut run) = (false, 0);
        for k in 0..245 {
            let bit = random.next() < 0.5;
            run += 1;
            if bit != level {
                let rising = bit;
                let mut t = phase + k as f64 * BIT + 2e-9 * random.gauss();
                t += if rising { -wider / 2.0 } else { wider / 2.0 };
                if run == 1 {
                    t += late;
                }
                edges.push(t);
                (level, run) = (bit, 0);
            }
        }
        b.add(&sampled(&edges, 30e-9), 0.0, DT, Signal::Data { rate: Some(1.0 / BIT) }, 0.1).unwrap();
    }
    b
}

#[test]
fn data_gives_pattern_and_duty_parts() {
    let p = bits(12e-9, 16e-9, &mut Random(4)).parts().unwrap();
    assert!(p.distortion_found && (p.distortion - 16e-9).abs() < 2e-9, "{p:?}");
    let pattern = p.pattern.expect("a pattern");
    assert!((pattern - 12e-9).abs() < 3e-9, "{p:?}");
    assert!(p.tones.iter().all(|t| t.from_sampling), "{p:?}");
    assert!((p.rest - 2e-9).abs() < 1.5e-9, "{p:?}");

    let clean = bits(0.0, 0.0, &mut Random(4)).parts().unwrap();
    assert!(clean.pattern_looked && clean.pattern.is_none() && !clean.distortion_found, "{clean:?}");
    assert!(clean.tones.iter().all(|t| t.from_sampling), "{clean:?}");
}

#[test]
fn the_model_holds_all_values_and_the_file_every_edge() {
    let b = clocked(10, PERIOD, RISE, &mut Random(8), |_, _, r| 5e-9 * r.gauss());
    let p = b.parts().unwrap();
    let model = b.model(&p, -30e-9, 30e-9, 40);
    assert!((model.iter().sum::<f64>() - 1.0).abs() < 0.01, "{}", model.iter().sum::<f64>());
    assert_eq!(b.to_csv().lines().count(), p.edges + 1);
    assert_eq!(b.errors(Some(true)).count() + b.errors(Some(false)).count(), p.edges);
    assert!(!b.last().is_empty());
    assert!(!b.spectrum().is_empty());
}

/// Many clean signals, none of which may be given a part it does not have. Slow, so:
/// `cargo test breakdown -- --ignored`, after a change to what is claimed.
#[test]
#[ignore]
fn stress() {
    let (mut tones, mut duty, mut pattern, mut trials, mut unexplained) = (0, 0, 0, 0, 0);
    let mut r = Random(12345);
    for trial in 0..600u64 {
        let period = 200e-9 * (1.0 + 24.0 * r.next().powi(2));
        let rise = [1e-9_f64, 8e-9, 15e-9, 40e-9, 150e-9][trial as usize % 5].min(period / 4.0);
        let jitter = [0.0, 0.5e-9, 3e-9, 10e-9][(trial / 5) as usize % 4];
        let noise = [0.0, 0.03, 0.15][(trial / 20) as usize % 3];
        let captures = [8, 40, 500][(trial / 60) as usize % 3];
        let mut b = Breakdown::default();
        let mut random = Random(trial * 7919 + 1);
        for _ in 0..captures {
            let phase = random.next() * period;
            let edges: Vec<f64> = (0..)
                .map(|k| phase + k as f64 * period / 2.0)
                .take_while(|&t| t < N as f64 * DT - period / 2.0)
                .map(|t| t + jitter * random.gauss())
                .collect();
            let mut d = sampled(&edges, rise);
            for v in &mut d {
                *v = ((*v as f64 + noise * random.gauss()) / 0.04).round() as f32 * 0.04;
            }
            let _ = b.add(&d, 0.0, DT, CLOCK, 0.1);
        }
        let Some(p) = b.parts() else { continue };
        if b.captures < FEWEST_CAPTURES {
            continue;
        }
        trials += 1;
        let t: Vec<_> = p.tones.iter().filter(|t| !t.from_sampling).collect();
        tones += !t.is_empty() as u32;
        duty += p.distortion_found as u32;
        pattern += p.pattern.is_some() as u32;
        if p.verdict == Verdict::Unexplained {
            unexplained += 1
        }
    }
    assert!(trials > 500, "{trials}");
    assert_eq!((tones, duty, pattern, unexplained), (0, 0, 0, 0));
}

#[test]
#[ignore]
fn stress_data() {
    let (mut tones, mut duty, mut pattern, mut trials, mut unexplained) = (0, 0, 0, 0, 0);
    let mut r = Random(999);
    for trial in 0..450u64 {
        let bit = 80e-9 * (1.0 + 10.0 * r.next().powi(2));
        let rise = [1e-9_f64, 8e-9, 15e-9, 30e-9, 60e-9][trial as usize % 5].min(bit / 3.0);
        let jitter = [0.0, 0.5e-9, 3e-9][(trial / 5) as usize % 3];
        let captures = [8, 40, 500][(trial / 15) as usize % 3];
        let mut b = Breakdown::default();
        let mut random = Random(trial * 7919 + 1);
        for _ in 0..captures {
            let phase = random.next() * bit;
            let mut level = false;
            let mut edges = Vec::new();
            for k in 0..((N as f64 * DT / bit) as usize - 1) {
                let next = random.next() < 0.5;
                if next != level {
                    edges.push(phase + k as f64 * bit + jitter * random.gauss());
                    level = next;
                }
            }
            let _ = b.add(&sampled(&edges, rise), 0.0, DT, Signal::Data { rate: Some(1.0 / bit) }, 0.1);
        }
        let Some(p) = b.parts() else { continue };
        if b.captures < FEWEST_CAPTURES {
            continue;
        }
        trials += 1;
        let t: Vec<_> = p.tones.iter().filter(|t| !t.from_sampling).collect();
        tones += !t.is_empty() as u32;
        duty += p.distortion_found as u32;
        pattern += p.pattern.is_some() as u32;
        if p.verdict == Verdict::Unexplained {
            unexplained += 1
        }
    }
    assert!(trials > 300, "{trials}");
    assert_eq!((tones, duty, pattern, unexplained), (0, 0, 0, 0));
}

/// Noise that wanders slowly is no tone.
#[test]
#[ignore]
fn stress_wander() {
    let mut found = 0;
    for seed in 1..=60 {
        let mut wander = 0.0;
        let b = clocked(if seed % 2 == 0 { 40 } else { 600 }, PERIOD, RISE, &mut Random(seed), |_, rising, r| {
            if rising {
                wander = 0.9 * wander + 3e-9 * r.gauss()
            }
            wander
        });
        let p = b.parts().unwrap();
        found += p.tones.iter().any(|t| !t.from_sampling) as u32;
    }
    assert!(found <= 2, "false tones in {found} of 60");
}
