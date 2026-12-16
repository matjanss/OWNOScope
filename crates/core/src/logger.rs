//! A slow log of readings: one row for each stretch of time, with the mean, lowest and
//! highest of every chosen reading over the captures made in it.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::acquisition::{Frame, clock_text};
use crate::analysis;
use crate::measure::{DelaySettings, Metric};
use crate::settings::MAX_CHANNELS;
use crate::settings::MathOp;

/// Seconds between rows that can be chosen; 0 gives a row for every capture.
pub const INTERVALS: [f64; 8] = [0.0, 0.5, 1.0, 5.0, 10.0, 60.0, 600.0, 3600.0];
/// Rows kept in memory; a file keeps them all.
const MAX_ROWS: usize = 500_000;
/// `Column::trace` of the math trace; below it are the channels.
pub const MATH: usize = MAX_CHANNELS;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Column {
    pub trace: usize,
    pub metric: Metric,
}

impl Column {
    pub fn label(self) -> String {
        let trace = ["CH1", "CH2", "CH3", "CH4", "Math"][self.trace.min(MATH)];
        format!("{trace} {}", self.metric.label())
    }

    /// The name in a file, without spaces.
    fn key(self) -> String {
        let name: String = self.metric.label().to_lowercase().replace(' ', "_").replace(['+', '−', '→'], "");
        let sign = match self.metric {
            Metric::Duty | Metric::PosWidth => "pos_",
            Metric::NegDuty | Metric::NegWidth => "neg_",
            _ => "",
        };
        format!("{}_{sign}{name}", ["ch1", "ch2", "ch3", "ch4", "math"][self.trace.min(MATH)])
    }
}

/// What to log, and how often.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// Seconds from one row to the next; 0 for a row per capture.
    pub interval: f64,
    /// Which channels, and the math trace (`MATH`).
    pub of: [bool; MATH + 1],
    pub metrics: Vec<Metric>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            interval: 1.0,
            of: [true, true, false, false, false],
            metrics: vec![Metric::Mean, Metric::Vpp, Metric::Frequency],
        }
    }
}

impl Setup {
    pub fn columns(&self) -> Vec<Column> {
        (0..=MATH)
            .filter(|&t| self.of[t])
            .flat_map(|trace| self.metrics.iter().map(move |&metric| Column { trace, metric }))
            .collect()
    }
}

/// The values of one reading in one stretch of time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub mean: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    /// When the first capture of the row was taken, in seconds since 1970.
    pub time: f64,
    pub captures: u32,
    /// One for each column; `None` where no capture had the reading.
    pub cells: Vec<Option<Cell>>,
}

/// The row being collected.
struct Bucket {
    time: f64,
    captures: u32,
    /// Number, sum, lowest and highest of each column.
    sums: Vec<(u32, f64, f64, f64)>,
}

pub struct Logger {
    pub columns: Vec<Column>,
    /// Units of the columns' traces, from the first capture.
    pub units: [String; MATH + 1],
    interval: f64,
    pub rows: Vec<Row>,
    /// Rows that no longer fit in memory.
    pub dropped: usize,
    bucket: Option<Bucket>,
    file: Option<(File, PathBuf)>,
    /// Why writing the file stopped.
    pub problem: Option<String>,
    math: MathOp,
    /// Only this stretch of each capture, in seconds from the trigger.
    pub span: Option<(f64, f64)>,
}

impl Logger {
    /// Start a log, written to `file` row by row when one is given.
    pub fn start(setup: &Setup, math: MathOp, file: Option<PathBuf>) -> Result<Logger, String> {
        let columns = setup.columns();
        if columns.is_empty() {
            return Err("choose at least one trace and one reading".into());
        }
        let file = match file {
            Some(path) => {
                let mut f = File::create(&path).map_err(|e| e.to_string())?;
                writeln!(f, "{}", header(&columns)).map_err(|e| e.to_string())?;
                Some((f, path))
            }
            None => None,
        };
        Ok(Logger {
            columns,
            units: Default::default(),
            interval: setup.interval,
            rows: Vec::new(),
            dropped: 0,
            bucket: None,
            file,
            problem: None,
            math,
            span: None,
        })
    }

    pub fn file(&self) -> Option<&PathBuf> {
        self.file.as_ref().map(|f| &f.1)
    }

    /// Add the readings of a capture.
    pub fn add(&mut self, f: &Frame) {
        self.tick(f.time);
        let (from, to) = self.span.unwrap_or((f.settings.t_left(), f.settings.t_right()));
        let a = analysis::analyze(f, from, to, &DelaySettings::default(), self.math);
        for c in 0..MAX_CHANNELS {
            self.units[c] = f.settings.ch[c].unit().into();
        }
        if let Some(m) = analysis::math_trace(self.math, f) {
            self.units[MATH] = m.unit.into();
        }
        let both_good = !a.clipped.contains(&true);
        let values: Vec<Option<f64>> = self
            .columns
            .iter()
            .map(|col| {
                // An overloaded capture reads wrong: leave it out.
                let m = match col.trace {
                    MATH => a.math.filter(|_| !a.math_clipped),
                    c => a.meas[c].filter(|_| !a.clipped[c] && (!col.metric.uses_both_channels() || both_good)),
                };
                col.metric.value(&m?)
            })
            .collect();
        self.collect(f.time, &values);
    }

    fn collect(&mut self, time: f64, values: &[Option<f64>]) {
        let n = self.columns.len();
        let b = self.bucket.get_or_insert_with(|| Bucket {
            time,
            captures: 0,
            sums: vec![(0, 0.0, f64::MAX, f64::MIN); n],
        });
        b.captures += 1;
        for (s, v) in b.sums.iter_mut().zip(values) {
            if let Some(v) = *v {
                *s = (s.0 + 1, s.1 + v, s.2.min(v), s.3.max(v));
            }
        }
        if self.interval <= 0.0 {
            self.close();
        }
    }

    /// Finish the row being collected once its time is over.
    pub fn tick(&mut self, now: f64) {
        if self.bucket.as_ref().is_some_and(|b| now - b.time >= self.interval) {
            self.close();
        }
    }

    /// Finish the row being collected, however far it got.
    pub fn close(&mut self) {
        let Some(b) = self.bucket.take() else { return };
        let cells =
            b.sums.iter().map(|&(n, sum, min, max)| (n > 0).then(|| Cell { mean: sum / n as f64, min, max })).collect();
        let row = Row { time: b.time, captures: b.captures, cells };
        if let Some((f, path)) = &mut self.file {
            let first = self.rows.first().map_or(row.time, |r| r.time);
            if let Err(e) = writeln!(f, "{}", line(&row, first)).and_then(|_| f.flush()) {
                self.problem = Some(format!("writing {} stopped: {e}", path.display()));
                self.file = None;
            }
        }
        self.rows.push(row);
        if self.rows.len() > MAX_ROWS {
            // A tenth at a time: moving all the rows for every new one would be slow.
            // With a file, times there keep counting from its first row.
            let n = MAX_ROWS / 10;
            self.rows.drain(1..=n);
            self.dropped += n;
        }
    }

    /// All rows in memory as a file.
    pub fn csv(&self) -> String {
        let first = self.rows.first().map_or(0.0, |r| r.time);
        let mut out = header(&self.columns) + "\n";
        for r in &self.rows {
            out.push_str(&line(r, first));
            out.push('\n');
        }
        out
    }
}

fn header(columns: &[Column]) -> String {
    let mut out = "time_s,unix_s,utc,captures".to_string();
    for c in columns {
        let key = c.key();
        out.push_str(&format!(",{key},{key}_min,{key}_max"));
    }
    out
}

fn line(r: &Row, first: f64) -> String {
    let mut out = format!("{:.3},{:.3},{},{}", r.time - first, r.time, clock_text(r.time), r.captures);
    for c in &r.cells {
        match c {
            Some(c) => out.push_str(&format!(",{:.7e},{:.7e},{:.7e}", c.mean, c.min, c.max)),
            None => out.push_str(",,,"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::testutil::{frame, square};

    fn capture(time: f64, high: f32) -> Frame {
        let mut f = frame(Settings::default(), [Some(square(2000, 200, 0, 0.0, high)), None]);
        f.time = time;
        f
    }

    #[test]
    fn rows_hold_the_mean_and_extremes_of_their_captures() {
        let setup = Setup { interval: 10.0, metrics: vec![Metric::Max, Metric::Frequency], ..Setup::default() };
        let mut log = Logger::start(&setup, MathOp::Off, None).unwrap();
        for (t, high) in [(100.0, 1.0), (104.0, 3.0), (112.0, 2.0)] {
            log.add(&capture(t, high));
        }
        assert_eq!(log.rows.len(), 1);
        let r = &log.rows[0];
        assert_eq!((r.time, r.captures), (100.0, 2));
        assert_eq!(r.cells[0], Some(Cell { mean: 2.0, min: 1.0, max: 3.0 }));
        // CH2 is off.
        assert_eq!(r.cells[2], None);
        // Nothing more arrives: the time alone finishes the row.
        log.tick(121.0);
        assert_eq!(log.rows.len(), 1);
        log.tick(122.0);
        assert_eq!(log.rows.len(), 2);
        let csv = log.csv();
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[0].starts_with("time_s,unix_s,utc,captures,ch1_max,ch1_max_min,ch1_max_max,ch1_frequency"));
        assert!(lines[2].starts_with("12.000,112.000,00:01:52.000,1,2.0000000e0,"), "{}", lines[2]);
        assert!(lines.iter().all(|l| l.matches(',').count() == lines[0].matches(',').count()));
    }

    #[test]
    fn a_log_writes_its_file_row_by_row() {
        let path = std::env::temp_dir().join(format!("ownoscope-log-{}.csv", std::process::id()));
        let setup = Setup { interval: 0.0, of: [true, false, false, false, false], ..Setup::default() };
        let mut log = Logger::start(&setup, MathOp::Off, Some(path.clone())).unwrap();
        log.add(&capture(1.0, 1.0));
        log.add(&capture(2.0, 1.0));
        // Already there, before the log is ended.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), log.csv());
        let _ = std::fs::remove_file(path);
        assert!(Logger::start(&Setup { metrics: Vec::new(), ..setup }, MathOp::Off, None).is_err());
    }

    #[test]
    fn every_column_has_its_own_name_in_a_file() {
        let setup = Setup { of: [true; MATH + 1], metrics: Metric::ALL.to_vec(), ..Setup::default() };
        let mut keys: Vec<String> = setup.columns().into_iter().map(Column::key).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }
}
