//! Recording every sample to a file, without gaps: roll mode hands out the newest
//! samples all the time, and each block is joined to the one before it. The joining
//! and the file are here, tested; the capture thread drives them.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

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

/// How a recording stands.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Progress {
    /// Samples per channel written.
    pub samples: u64,
    /// Places where the record is broken, and the samples missing there.
    pub gaps: u32,
    pub lost: u64,
    /// Time from the first sample to the last.
    pub seconds: f64,
}

impl Progress {
    pub fn text(&self) -> String {
        let gaps = match self.gaps {
            0 => "no gaps".into(),
            n => format!("{n} gaps, about {} samples missing", self.lost),
        };
        format!("{} samples over {:.2} s, {gaps}", self.samples, self.seconds)
    }
}

/// A recording being written: CSV, or a WAV file of 32-bit numbers where the name
/// ends in `.wav`.
pub struct Recording {
    file: BufWriter<File>,
    path: PathBuf,
    wav: bool,
    rate: f64,
    channels: usize,
    pub progress: Progress,
    /// Time slots taken, missing ones included.
    slots: u64,
}

/// Bytes of the WAV header written here.
const WAV_HEADER: u32 = 44;

fn wav_header(rate: u32, channels: u16, data: u32) -> Vec<u8> {
    let frame = 4 * channels;
    let mut out = b"RIFF".to_vec();
    out.extend((WAV_HEADER - 8).saturating_add(data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // IEEE floating point.
    out.extend(3u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * frame as u32).to_le_bytes());
    out.extend(frame.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    out
}

impl Recording {
    /// A new file for channels with these column names, such as `ch1_V`.
    pub fn create(path: &Path, rate: f64, columns: &[String]) -> Result<Recording, String> {
        if columns.is_empty() {
            return Err("no channel is on".into());
        }
        let wav = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        if wav && !(rate >= 1.0 && rate.fract() == 0.0) {
            return Err("a sound file cannot hold this sample rate: choose CSV".into());
        }
        let fail = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = BufWriter::new(File::create(path).map_err(fail)?);
        let head = match wav {
            true => wav_header(rate as u32, columns.len() as u16, 0),
            false => format!("time_s,{}\n", columns.join(",")).into_bytes(),
        };
        file.write_all(&head).map_err(fail)?;
        Ok(Recording {
            file,
            path: path.to_path_buf(),
            wav,
            rate,
            channels: columns.len(),
            progress: Progress::default(),
            slots: 0,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Add samples, all channels alike long, after `lost` missing ones. A sound file
    /// holds zeros for those; in CSV the time jumps.
    pub fn write(&mut self, channels: &[&[f32]], lost: u64, gap: bool) -> Result<(), String> {
        debug_assert_eq!(channels.len(), self.channels);
        let n = channels.iter().map(|c| c.len()).min().unwrap_or(0);
        let path = &self.path;
        let fail = |e: std::io::Error| format!("{}: {e}", path.display());
        self.progress.gaps += gap as u32;
        self.progress.lost += lost;
        if self.wav {
            // Four gigabytes is all a sound file can say it holds.
            let size = (self.slots + lost + n as u64) * 4 * self.channels as u64;
            if size > (u32::MAX - WAV_HEADER) as u64 {
                return Err(format!("{}: the sound file is full", path.display()));
            }
            for _ in 0..lost * self.channels as u64 {
                self.file.write_all(&0f32.to_le_bytes()).map_err(fail)?;
            }
        }
        self.slots += lost;
        for i in 0..n {
            if self.wav {
                for c in channels {
                    self.file.write_all(&c[i].to_le_bytes()).map_err(fail)?;
                }
            } else {
                write!(self.file, "{:.7}", self.slots as f64 / self.rate).map_err(fail)?;
                for c in channels {
                    write!(self.file, ",{:.5}", c[i]).map_err(fail)?;
                }
                self.file.write_all(b"\n").map_err(fail)?;
            }
            self.slots += 1;
        }
        self.progress.samples += n as u64;
        self.progress.seconds = self.slots as f64 / self.rate;
        Ok(())
    }

    /// Write out what is held back, and in a sound file how long it is.
    pub fn finish(mut self) -> Result<Progress, String> {
        let mut end = || -> std::io::Result<()> {
            self.file.flush()?;
            if self.wav {
                let data = (self.slots * 4 * self.channels as u64) as u32;
                self.file.seek(SeekFrom::Start(0))?;
                self.file.write_all(&wav_header(self.rate as u32, self.channels as u16, data))?;
                self.file.flush()?;
            }
            Ok(())
        };
        end().map_err(|e| format!("{}: {e}", self.path.display()))?;
        Ok(self.progress)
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

    #[test]
    fn files_hold_the_samples_and_their_times() {
        let dir = std::env::temp_dir().join(format!("ownoscope-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let columns = ["ch1_V".to_string(), "ch2_V".to_string()];
        let csv = dir.join("a.csv");
        let mut r = Recording::create(&csv, 1000.0, &columns).unwrap();
        r.write(&[&[1.0, 2.0], &[-1.0, -2.0]], 0, false).unwrap();
        r.write(&[&[3.0], &[-3.0]], 5, true).unwrap();
        let p = r.finish().unwrap();
        assert_eq!((p.samples, p.gaps, p.lost, p.seconds), (3, 1, 5, 0.008));
        let text = std::fs::read_to_string(&csv).unwrap();
        assert_eq!(
            text,
            "time_s,ch1_V,ch2_V\n0.0000000,1.00000,-1.00000\n0.0010000,2.00000,-2.00000\n\
             0.0070000,3.00000,-3.00000\n"
        );
        let wav = dir.join("a.wav");
        let mut r = Recording::create(&wav, 1000.0, &columns[..1]).unwrap();
        r.write(&[&[1.5]], 0, false).unwrap();
        r.write(&[&[2.5]], 2, true).unwrap();
        r.finish().unwrap();
        let bytes = std::fs::read(&wav).unwrap();
        assert_eq!(bytes.len(), 44 + 4 * 4);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 16);
        assert_eq!(f32::from_le_bytes(bytes[56..60].try_into().unwrap()), 2.5);
        assert!(Recording::create(&wav, 0.5, &columns[..1]).is_err());
        assert!(Recording::create(&csv, 1000.0, &[]).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
