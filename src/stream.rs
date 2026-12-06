//! Recording every sample to a file, without gaps: roll mode hands out the newest
//! samples all the time, and each block is joined to the one before it (the joining is
//! the driver's: `ownoscope_instruments::owon_vds::stream`). The file is here, tested;
//! the capture thread drives them.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub use ownoscope_instruments::owon_vds::stream::{MOST_RATE, Stitcher, unsettled};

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
