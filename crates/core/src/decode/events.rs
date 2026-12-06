//! What the decoders of packet protocols (CAN, LIN, 1-Wire) read: a row of fields.

/// One field on the bus; times are relative to the trigger point.
#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub t_start: f64,
    pub t_end: f64,
    /// What it is, such as "identifier" or "data".
    pub name: &'static str,
    /// The value, and how many bits it has.
    pub value: Option<(u32, u8)>,
    /// What there is to say about it, such as "ok" for a checksum.
    pub note: String,
    pub error: bool,
}

impl Event {
    /// The value in hexadecimal, or nothing. A length is a count: in decimal,
    /// and so are the numbers of a card.
    pub fn hex(&self) -> String {
        match self.value {
            Some((v, _)) if matches!(self.name, "length" | "facility" | "card") => v.to_string(),
            Some((v, bits)) => super::hex(v, bits),
            None => String::new(),
        }
    }

    /// The printable character of a byte of data.
    pub fn text(&self) -> String {
        match self.value {
            Some((v, 8)) if self.name == "data" => super::char_text(v),
            _ => String::new(),
        }
    }

    /// The two lines of its box on the screen.
    pub fn label(&self) -> (String, String) {
        let hex = self.hex();
        let top = match self.name {
            "data" => hex.clone(),
            "identifier" => format!("ID {hex}"),
            "length" => format!("L{}", self.value.map_or(0, |v| v.0)),
            "CRC" => "CRC".into(),
            "checksum" => format!("C {hex}"),
            "acknowledge" => "ACK".into(),
            "ROM command" => format!("cmd {hex}"),
            "ROM byte" => hex.clone(),
            other if hex.is_empty() => other.to_string(),
            other => format!("{other} {hex}"),
        };
        (top, self.note.clone())
    }
}

/// Whether a field named `name` begins a frame; `starts` holds one name, or several
/// separated by `|`.
pub fn begins(name: &str, starts: &str) -> bool {
    starts.split('|').any(|s| s == name)
}

/// One line per frame or transfer, fields separated by spaces. `starts` names the
/// fields that begin a new one (`begins`).
pub fn as_text(events: &[Event], starts: &str) -> String {
    let mut out = String::new();
    for e in events {
        if !out.is_empty() {
            out.push(if begins(e.name, starts) { '\n' } else { ' ' });
        }
        let hex = e.hex();
        match e.name {
            "data" | "ROM byte" => out.push_str(&hex),
            name if hex.is_empty() => out.push_str(name),
            name => out.push_str(&format!("{name} {hex}")),
        }
        if !e.note.is_empty() {
            out.push_str(&format!(" ({})", e.note));
        }
    }
    out
}

pub const LIST_HEADS: [&str; 5] = ["Time", "Field", "Hex", "Text", "Note"];

pub fn to_csv(events: &[Event]) -> String {
    let mut out = "start_s,end_s,field,hex,decimal,text,note,error\n".to_string();
    for e in events {
        let decimal = e.value.map_or(String::new(), |v| v.0.to_string());
        out.push_str(&format!(
            "{:.9e},{:.9e},{},{},{decimal},{},{},{}\n",
            e.t_start,
            e.t_end,
            e.name,
            e.hex(),
            cell(&e.text()),
            cell(&e.note),
            if e.error { "error" } else { "" }
        ));
    }
    out
}

/// A text as a CSV cell: quoted, as it can hold commas, quotes or spaces.
fn cell(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// Where the levels change: the index of the first sample at the new level.
pub(super) fn changes(levels: &[bool]) -> Vec<usize> {
    (1..levels.len()).filter(|&i| levels[i] != levels[i - 1]).collect()
}

/// Levels for tests: stretches of (level, samples).
#[cfg(test)]
pub(super) fn stretches(list: &[(bool, usize)]) -> super::Logic {
    let levels = list.iter().flat_map(|&(l, n)| std::iter::repeat_n(l, n)).collect();
    super::Logic { levels, level: 0.5, hysteresis: 0.1 }
}

/// Levels for tests: stretches of (level, seconds), sampled every `dt` seconds.
#[cfg(test)]
pub(super) fn sampled(line: &[(bool, f64)], dt: f64) -> super::Logic {
    let mut levels = Vec::new();
    let mut end = 0.0;
    for &(level, time) in line {
        end += time;
        levels.resize((end / dt).round() as usize, level);
    }
    super::Logic { levels, level: 0.5, hysteresis: 0.1 }
}
