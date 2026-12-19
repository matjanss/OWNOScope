//! `--mcp`: a Model Context Protocol server on standard input and output, so that an
//! AI agent can set the scope and read captures. Its tools are made of the commands of
//! remote control, carried out here or sent to a running program over TCP.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::headless::Session;
use crate::scpi::{self, Instrument, Reply};
use crate::settings::{Settings, SourcePref};

/// Versions of the protocol this server speaks, the newest last.
const VERSIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
/// Samples per channel handed to an agent unless it asks otherwise, and at most.
const POINTS: usize = 500;
const MOST_POINTS: usize = 5000;

/// The way to the scope.
pub enum Link {
    /// This process runs the capture thread.
    Here { instrument: Box<Instrument>, _session: Session },
    /// A window or `--scpi` elsewhere.
    There(BufReader<TcpStream>),
}

impl Link {
    pub fn here(demo: bool) -> Link {
        let source = if demo { SourcePref::Demo } else { SourcePref::Scope };
        let session = Session::start(Settings { source, ..Settings::default() });
        let instrument = Box::new(Instrument::new(session.core.clone()));
        Link::Here { instrument, _session: session }
    }

    pub fn there(address: &str) -> Result<Link, String> {
        let stream = TcpStream::connect(address).map_err(|e| format!("{address}: {e}"))?;
        // A sweep and auto set at slow timebases are the longest waits.
        stream.set_read_timeout(Some(Duration::from_secs(300))).map_err(|e| e.to_string())?;
        Ok(Link::There(BufReader::new(stream)))
    }

    /// Send one line; the answer, if it holds a query.
    fn send(&mut self, command: &str) -> Result<String, String> {
        let query = command.split_whitespace().next().is_some_and(|head| head.ends_with('?'));
        match self {
            Link::Here { instrument, .. } => match instrument.line(command).pop() {
                Some(Reply::Text(t)) => Ok(t),
                Some(Reply::Block(_)) => Err("binary data is not for this server".into()),
                None => Ok(String::new()),
            },
            Link::There(stream) => {
                let lost = |e: std::io::Error| format!("the connection to the scope program failed: {e}");
                stream.get_mut().write_all(format!("{command}\n").as_bytes()).map_err(lost)?;
                let mut answer = String::new();
                if query && stream.read_line(&mut answer).map_err(lost)? == 0 {
                    return Err("the scope program closed the connection".into());
                }
                Ok(answer.trim_end().to_string())
            }
        }
    }

    /// Carry out one command; the answer, and what the program complained about.
    fn run(&mut self, command: &str) -> Result<(String, Vec<String>), String> {
        let answer = self.send(command)?;
        let mut errors = Vec::new();
        while errors.len() < 20 {
            let e = self.send(":SYSTem:ERRor?")?;
            if e.is_empty() || e.starts_with("0,") {
                break;
            }
            errors.push(e.split_once(',').map_or(e.as_str(), |p| p.1).trim_matches('"').to_string());
        }
        Ok((answer, errors))
    }

    /// Carry out a command that has to succeed.
    fn ask(&mut self, command: &str) -> Result<String, String> {
        let (answer, errors) = self.run(command)?;
        if errors.is_empty() { Ok(answer) } else { Err(errors.join("; ")) }
    }
}

fn tools() -> Value {
    let object = |properties: Value, required: &[&str]| json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false });
    let tool = |name: &str, description: &str, schema: Value| json!({ "name": name, "description": description, "inputSchema": schema });
    let one_of = |values: &[&str]| json!({ "type": "string", "enum": values });
    let number = |text: &str| json!({ "type": "number", "description": text });
    let channels = json!({
        "type": "array",
        "items": object(json!({
            "channel": { "type": "integer", "enum": [1, 2] },
            "on": { "type": "boolean" },
            "volts_per_div": number("at the probe tip; the nearest range is used (5 mV to 5 V with a x1 probe)"),
            "position_div": number("place of the 0 V line, divisions above the centre, -4 to 4"),
            "coupling": one_of(&["DC", "AC", "GND"]),
            "probe": number("probe attenuation, 1 or 10"),
            "invert": { "type": "boolean" },
        }), &["channel"]),
    });
    let trigger = object(
        json!({
            "source": { "type": "integer", "enum": [1, 2] },
            "mode": one_of(&["auto", "normal", "single"]),
            "type": one_of(&["edge", "pulse", "slope"]),
            "slope": one_of(&["positive", "negative"]),
            "level": number("volts at the probe tip"),
            "level2": number("the other level of the slope trigger"),
            "width_is": one_of(&["longer", "equal", "shorter"]),
            "width_s": number("pulse width or edge time for pulse and slope triggers"),
            "holdoff_s": number("100e-9 to 10"),
        }),
        &[],
    );
    json!({ "tools": [
        tool(
            "scope_status",
            "The oscilloscope's connection state and all its settings (channels, timebase, trigger).",
            object(json!({}), &[]),
        ),
        tool(
            "scope_configure",
            "Change settings of the two-channel oscilloscope (OWON VDS1022). Only what is given changes. The \
             screen is 10 divisions wide and 8 high. Returns the settings as they then are.",
            object(json!({
                "channels": channels,
                "time_per_div_s": number("5e-9 to 100; the nearest step is used. From 0.5 on the trace rolls"),
                "trigger_position": number("where the trigger sits on screen, 0 = left edge, 1 = right edge"),
                "trigger": trigger,
                "acquire": one_of(&["sample", "peak", "high_resolution"]),
                "average": number("captures averaged, 1 to 64"),
                "high_resolution_samples": number("samples that high_resolution takes the mean of: 0 as many as the screen allows (up to 16), or 2 to 200"),
            }), &[]),
        ),
        tool(
            "scope_control",
            "run, stop, single (one triggered capture, then stop), force (capture now in normal or single mode), \
             auto_set (find ranges, timebase and trigger for the signals) or reset (default settings).",
            object(
                json!({ "action": one_of(&["run", "stop", "single", "force", "auto_set", "reset"]) }),
                &["action"],
            ),
        ),
        tool(
            "scope_measure",
            "Take one capture and return its readings per channel (frequency, voltages, times, duty and more) in \
             volts, seconds and hertz; ratios from 0 to 1, phase in degrees. null where a reading does not exist.",
            object(json!({ "channel": { "type": "integer", "enum": [1, 2], "description": "both if left out" } }), &[]),
        ),
        tool(
            "scope_waveform",
            "Take one capture and return the samples on screen. Long records are reduced to at most max_points \
             values as pairs of lowest and highest, so that short pulses stay visible.",
            object(json!({
                "channel": { "type": "integer", "enum": [1, 2], "description": "both if left out" },
                "max_points": { "type": "integer", "minimum": 2, "maximum": MOST_POINTS, "default": POINTS },
            }), &[]),
        ),
        tool(
            "generator_set",
            "Choose a signal source and what it puts out (the test generator, a Siglent SDG, a JDS6600 or the \
             computer's sound output). Only what is given changes. A source that the program's window holds is \
             busy. Returns the generator's state.",
            object(json!({
                "source": one_of(&["test", "siglent", "jds6600", "sound"]),
                "port": { "type": "string", "description": "serial port or network address; empty finds it" },
                "shape": one_of(&["sine", "square", "pulse", "triangle", "ramp", "rdown", "dc", "noise", "pink"]),
                "frequency_hz": number("hertz"),
                "level": number("the source's own unit: volts peak to peak, percent of full scale for sound"),
                "offset": number("volts, where the source has one"),
                "output": { "type": "boolean", "description": "true puts the signal out, false switches the source off" },
            }), &[]),
        ),
        tool(
            "generator_sweep",
            "Sweep the chosen source in steps through something wired from the source to CH1 and its output to \
             CH2 (or the channels named), and return its frequency response: frequency, gain in dB and phase in \
             degrees per point. Takes from seconds to minutes; the scope's settings are put back after.",
            object(json!({
                "from_hz": number("lowest frequency"),
                "to_hz": number("highest frequency"),
                "points_per_decade": { "type": "integer", "minimum": 1, "maximum": 1000, "default": 10 },
                "input_channel": { "type": "integer", "enum": [1, 2, 3, 4], "description": "default 1" },
                "output_channel": { "type": "integer", "enum": [1, 2, 3, 4], "description": "default 2" },
            }), &["from_hz", "to_hz"]),
        ),
        tool(
            "generator_impedance",
            "Sweep the chosen source through a reference resistor in series with the device under test, and \
             return the device's impedance over frequency (ohms and degrees per point) and, where the curve \
             has a resonance peak, the loudspeaker driver parameters Re, Fs, Zmax, Qms, Qes and Qts. CH1 measures the \
             source's side of the resistor (device and resistor together), CH2 the device alone, or name \
             the channels. Takes from seconds to minutes; the scope's settings are put back after.",
            object(json!({
                "resistor_ohms": number("the reference resistor, ohms"),
                "from_hz": number("lowest frequency"),
                "to_hz": number("highest frequency"),
                "points_per_decade": { "type": "integer", "minimum": 1, "maximum": 1000, "default": 10 },
                "source_side_channel": { "type": "integer", "enum": [1, 2, 3, 4], "description": "default 1" },
                "device_channel": { "type": "integer", "enum": [1, 2, 3, 4], "description": "default 2" },
            }), &["resistor_ohms", "from_hz", "to_hz"]),
        ),
        tool(
            "generator_sine_sweep",
            "Play an exponential sine sweep once on the sound output, record it on one channel and return the \
             response in dB, the harmonic distortion by order (dB below the fundamental) and THD per frequency, \
             and the delay. The sound output is the source: choose it first with `:GENerator:SOURce SOUNd` \
             through scope_command. Connect what comes out of the system under test to the input channel. \
             Takes about as long as the sweep plus ten seconds; the scope's settings are put back after.",
            object(json!({
                "from_hz": number("lowest frequency, from 1 Hz"),
                "to_hz": number("highest frequency, up to 0.45 of the sound output's sample rate"),
                "seconds": { "type": "number", "minimum": 0.5, "maximum": 10, "default": 5 },
                "impulse_response_ms": { "type": "number", "default": 100, "description": "how much of the impulse response counts" },
                "highest_harmonic": { "type": "integer", "minimum": 2, "maximum": 9, "default": 5 },
                "input_channel": { "type": "integer", "enum": [1, 2, 3, 4], "description": "default 1" },
            }), &["from_hz", "to_hz"]),
        ),
        tool(
            "generator_tone_test",
            "Play a distortion test signal once on the sound output, record it on one channel and read it: \
             SMPTE IMD (60 Hz and 7 kHz), DIN IMD (250 Hz and 8 kHz), CCIF twin tone (19 and 20 kHz), a twin \
             tone swept in steps, a multitone, or noise of a chosen crest factor. Answers the figures (IMD in \
             per cent, crest factors, flatness) and the rows `series,frequency_hz,value`. The sound output is the \
             source: choose it first with `:GENerator:SOURce SOUNd` through scope_command. The scope's converter \
             has 8 bits: distortion much below 0.5 % is not seen. The scope's settings are put back after.",
            object(json!({
                "kind": { "type": "string", "enum": ["SMPTE", "DIN", "CCIF", "SWEPT", "MULTITONE", "NOISE"] },
                "seconds": { "type": "number", "minimum": 1, "maximum": 10, "default": 4 },
                "input_channel": { "type": "integer", "enum": [1, 2, 3, 4], "description": "default 1" },
                "from_hz": number("multitone and noise: lowest frequency; swept: lowest pair's middle"),
                "to_hz": number("the highest"),
                "per_octave": number("multitone: tones an octave; swept: steps an octave; noise: crest factor in dB (4 to 12)"),
                "spacing_hz": number("swept: the distance between the tones, from 200 Hz"),
            }), &["kind"]),
        ),
        tool(
            "scope_command",
            "Send SCPI-style commands (separated by ;) for what the other tools do not cover, such as \
             :TRIGger:STATus? or :CAPTure? 30. See the remote control page of the program's manual.",
            object(json!({ "commands": { "type": "string" } }), &["commands"]),
        ),
    ] })
}

fn check(known: &[&str], args: &Map<String, Value>) -> Result<(), String> {
    match args.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown argument {k:?}")),
        None => Ok(()),
    }
}

fn text_of(v: &Value) -> Result<String, String> {
    match v {
        Value::Bool(b) => Ok(if *b { "ON" } else { "OFF" }.into()),
        Value::Number(n) => Ok(n.to_string()),
        // One word: nothing that could be read as another command.
        Value::String(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphabetic()) => Ok(s.clone()),
        other => Err(format!("{other} is not a value")),
    }
}

/// The commands that make the changes asked of `scope_configure`.
fn configure_commands(args: &Map<String, Value>) -> Result<Vec<String>, String> {
    check(
        &["channels", "time_per_div_s", "trigger_position", "trigger", "acquire", "average", "high_resolution_samples"],
        args,
    )?;
    let mut out = Vec::new();
    for ch in args.get("channels").and_then(Value::as_array).into_iter().flatten() {
        let ch = ch.as_object().ok_or("a channel is an object")?;
        let known = ["channel", "on", "volts_per_div", "position_div", "coupling", "probe", "invert"];
        check(&known, ch)?;
        let n = ch.get("channel").and_then(Value::as_u64).filter(|n| (1..=2).contains(n)).ok_or("channel 1 or 2")?;
        // The probe first: the scale is meant at its tip.
        for (key, word) in [
            ("on", "DISPlay"),
            ("probe", "PROBe"),
            ("volts_per_div", "SCALe"),
            ("position_div", "POSition"),
            ("coupling", "COUPling"),
            ("invert", "INVert"),
        ] {
            if let Some(v) = ch.get(key) {
                out.push(format!(":CHANnel{n}:{word} {}", text_of(v)?));
            }
        }
    }
    if let Some(v) = args.get("time_per_div_s") {
        out.push(format!(":TIMebase:SCALe {}", text_of(v)?));
    }
    if let Some(v) = args.get("trigger_position") {
        out.push(format!(":TIMebase:POSition {}", text_of(v)?));
    }
    if let Some(t) = args.get("trigger") {
        let t = t.as_object().ok_or("trigger is an object")?;
        let known = ["source", "mode", "type", "slope", "level", "level2", "width_is", "width_s", "holdoff_s"];
        check(&known, t)?;
        for (key, word) in [
            ("source", "SOURce"),
            ("type", "TYPE"),
            ("slope", "SLOPe"),
            ("width_is", "WHEN"),
            ("width_s", "WIDTh"),
            ("holdoff_s", "HOLDoff"),
            ("mode", "MODE"),
        ] {
            if let Some(v) = t.get(key) {
                out.push(format!(":TRIGger:{word} {}", text_of(v)?));
            }
        }
        match (t.get("level"), t.get("level2")) {
            (Some(a), Some(b)) => out.push(format!(":TRIGger:LEVel {},{}", text_of(a)?, text_of(b)?)),
            (Some(a), None) => out.push(format!(":TRIGger:LEVel {}", text_of(a)?)),
            (None, Some(_)) => return Err("level2 comes with level".into()),
            (None, None) => {}
        }
    }
    if let Some(v) = args.get("acquire") {
        let mode = match v.as_str() {
            Some("sample") => "SAMPle",
            Some("peak") => "PEAK",
            Some("high_resolution") => "HRESolution",
            _ => return Err("acquire is sample, peak or high_resolution".into()),
        };
        out.push(format!(":ACQuire:MODE {mode}"));
    }
    if let Some(v) = args.get("high_resolution_samples") {
        out.push(format!(":ACQuire:HRESolution {}", text_of(v)?));
    }
    if let Some(v) = args.get("average") {
        out.push(format!(":ACQuire:AVERage {}", text_of(v)?));
    }
    Ok(out)
}

/// Which channels a tool is asked about, of those that are on.
fn channels_asked(link: &mut Link, args: &Map<String, Value>) -> Result<Vec<u64>, String> {
    if let Some(v) = args.get("channel") {
        let n = v.as_u64().filter(|n| (1..=2).contains(n)).ok_or("channel 1 or 2")?;
        return Ok(vec![n]);
    }
    let mut on = Vec::new();
    for n in 1..=2 {
        if link.ask(&format!(":CHANnel{n}:DISPlay?"))? == "1" {
            on.push(n);
        }
    }
    Ok(on)
}

/// At most `points` values of a trace: the lowest and highest of each stretch, in the
/// order they come.
fn reduce(d: &[f64], points: usize) -> Vec<f64> {
    if d.len() <= points {
        return d.to_vec();
    }
    let stretches = (points / 2).max(1);
    (0..stretches)
        .flat_map(|i| {
            let part = &d[i * d.len() / stretches..(i + 1) * d.len() / stretches];
            let extreme = |wanted: std::cmp::Ordering| {
                (0..part.len()).fold(0, |best, k| if part[k].total_cmp(&part[best]) == wanted { k } else { best })
            };
            let (a, b) = (extreme(std::cmp::Ordering::Less), extreme(std::cmp::Ordering::Greater));
            [part[a.min(b)], part[a.max(b)]]
        })
        .collect()
}

fn measure(link: &mut Link, args: &Map<String, Value>) -> Result<Value, String> {
    check(&["channel"], args)?;
    let channels = channels_asked(link, args)?;
    link.ask(":CAPTure?")?;
    let mut out = Map::new();
    let mut warnings = Vec::new();
    for n in channels {
        let (all, errors) = link.run(&format!(":MEASure:ALL? CH{n}"))?;
        if all.is_empty() {
            return Err(errors.join("; "));
        }
        warnings.extend(errors);
        let readings: Map<String, Value> = all
            .split(',')
            .filter_map(|pair| {
                let (name, v) = pair.split_once('=')?;
                let value = v.parse::<f64>().ok().filter(|_| v != scpi::NOT_A_NUMBER);
                Some((scpi::reading_label(name)?.to_string(), json!(value)))
            })
            .collect();
        out.insert(format!("CH{n}"), Value::Object(readings));
    }
    if !warnings.is_empty() {
        out.insert("warnings".into(), json!(warnings));
    }
    link.ask(":CAPTure:RELease")?;
    Ok(Value::Object(out))
}

fn waveform(link: &mut Link, args: &Map<String, Value>) -> Result<Value, String> {
    check(&["channel", "max_points"], args)?;
    let points = match args.get("max_points") {
        Some(v) => v.as_u64().filter(|&n| (2..=MOST_POINTS as u64).contains(&n)).ok_or("max_points: 2 to 5000")?,
        None => POINTS as u64,
    } as usize;
    let channels = channels_asked(link, args)?;
    link.ask(":WAVeform:FORMat ASCii")?;
    link.ask(":CAPTure?")?;
    let mut out = Map::new();
    for n in channels {
        let preamble = link.ask(&format!(":WAVeform:PREamble? CH{n}"))?;
        let fields: Vec<&str> = preamble.split(',').collect();
        let [count, dt, t0, unit, triggered] = fields[..] else { return Err("no preamble".into()) };
        let data = link.ask(&format!(":WAVeform:DATA? CH{n}"))?;
        let data: Vec<f64> = data.split(',').filter_map(|v| v.parse().ok()).collect();
        let (count, dt) = (count.parse::<usize>().unwrap_or(0), dt.parse::<f64>().unwrap_or(0.0));
        let values = reduce(&data, points);
        // Four digits are more than the converter's eight bits can tell.
        let rounded: Vec<f64> = values.iter().map(|v| format!("{v:.3e}").parse().unwrap_or(*v)).collect();
        out.insert(
            format!("CH{n}"),
            json!({
                "unit": unit,
                "triggered": triggered == "1",
                "first_time_s": t0.parse::<f64>().unwrap_or(0.0),
                "seconds_per_value": dt * count as f64 / values.len().max(1) as f64,
                "samples_captured": count,
                "reduced_to_min_max_pairs": values.len() < count,
                "values": rounded,
            }),
        );
    }
    link.ask(":CAPTure:RELease")?;
    Ok(Value::Object(out))
}

/// Carry out a tool; what it says.
fn call(link: &mut Link, name: &str, args: &Map<String, Value>) -> Result<String, String> {
    match name {
        "scope_status" => {
            check(&[], args)?;
            link.ask(":SYSTem:SETTings?")
        }
        "scope_configure" => {
            for command in configure_commands(args)? {
                link.ask(&command).map_err(|e| format!("{command}: {e}"))?;
            }
            link.ask(":SYSTem:SETTings?")
        }
        "scope_control" => {
            check(&["action"], args)?;
            let command = match args.get("action").and_then(Value::as_str) {
                Some("run") => ":RUN",
                Some("stop") => ":STOP",
                Some("single") => ":SINGle",
                Some("force") => ":FORCe",
                Some("reset") => "*RST",
                Some("auto_set") => ":AUToset?",
                _ => return Err("unknown action".into()),
            };
            let found = link.ask(command)?;
            Ok(format!("{found}\n{}", link.ask(":SYSTem:SETTings?")?).trim_start().to_string())
        }
        "scope_measure" => measure(link, args).map(|v| v.to_string()),
        "scope_waveform" => waveform(link, args).map(|v| v.to_string()),
        "generator_set" => {
            check(&["source", "port", "shape", "frequency_hz", "level", "offset", "output"], args)?;
            let mut out = Vec::new();
            if let Some(v) = args.get("source") {
                let port = args.get("port").and_then(Value::as_str).unwrap_or_default();
                if port.contains(['"', ';', '\n']) {
                    return Err("port: no quotes, semicolons or line breaks".into());
                }
                let kind =
                    v.as_str().filter(|k| k.chars().all(|c| c.is_ascii_alphanumeric())).ok_or("source: one word")?;
                out.push(format!(":GENerator:SOURce {kind},\"{port}\""));
            }
            for (key, word) in
                [("shape", "SHAPe"), ("frequency_hz", "FREQuency"), ("level", "LEVel"), ("offset", "OFFSet")]
            {
                if let Some(v) = args.get(key) {
                    out.push(format!(":GENerator:{word} {}", text_of(v)?));
                }
            }
            if let Some(v) = args.get("output") {
                out.push(format!(":GENerator:OUTPut {}", text_of(v)?));
            }
            for command in &out {
                link.ask(command)?;
            }
            let state = [
                ("source", ":GENerator:SOURce?"),
                ("shape", ":GENerator:SHAPe?"),
                ("frequency_hz", ":GENerator:FREQuency?"),
                ("level", ":GENerator:LEVel?"),
                ("offset", ":GENerator:OFFSet?"),
                ("output", ":GENerator:OUTPut?"),
            ];
            let mut now = Map::new();
            for (key, query) in state {
                now.insert(key.into(), json!(link.ask(query)?));
            }
            Ok(Value::Object(now).to_string())
        }
        "generator_sweep" => {
            check(&["from_hz", "to_hz", "points_per_decade", "input_channel", "output_channel"], args)?;
            let get = |key: &str| args.get(key).map(text_of).transpose();
            let (from, to) = (get("from_hz")?.ok_or("from_hz")?, get("to_hz")?.ok_or("to_hz")?);
            let per = get("points_per_decade")?.unwrap_or_else(|| "10".into());
            let pair = match (get("input_channel")?, get("output_channel")?) {
                (None, None) => String::new(),
                (a, b) => format!(",CH{},CH{}", a.unwrap_or_else(|| "1".into()), b.unwrap_or_else(|| "2".into())),
            };
            let summary = link.ask(&format!(":GENerator:SWEep:RUN? {from},{to},{per}{pair}"))?;
            let data = link.ask(":GENerator:SWEep:DATA?")?;
            let points: Vec<Value> = data
                .split(';')
                .filter_map(|p| {
                    let v: Vec<f64> = p.split(',').filter_map(|x| x.parse().ok()).collect();
                    (v.len() == 3).then(|| json!({ "frequency_hz": v[0], "gain_db": v[1], "phase_deg": v[2] }))
                })
                .collect();
            Ok(json!({ "summary": summary, "points": points }).to_string())
        }
        "generator_impedance" => {
            check(
                &["resistor_ohms", "from_hz", "to_hz", "points_per_decade", "source_side_channel", "device_channel"],
                args,
            )?;
            let get = |key: &str| args.get(key).map(text_of).transpose();
            let rref = get("resistor_ohms")?.ok_or("resistor_ohms")?;
            let (from, to) = (get("from_hz")?.ok_or("from_hz")?, get("to_hz")?.ok_or("to_hz")?);
            let per = get("points_per_decade")?.unwrap_or_else(|| "10".into());
            let pair = match (get("source_side_channel")?, get("device_channel")?) {
                (None, None) => String::new(),
                (a, b) => format!(",CH{},CH{}", a.unwrap_or_else(|| "1".into()), b.unwrap_or_else(|| "2".into())),
            };
            let summary = link.ask(&format!(":GENerator:IMPedance:RUN? {rref},{from},{to},{per}{pair}"))?;
            let data = link.ask(":GENerator:IMPedance:DATA?")?;
            let points: Vec<Value> = data
                .split(';')
                .filter_map(|p| {
                    let v: Vec<f64> = p.split(',').filter_map(|x| x.parse().ok()).collect();
                    (v.len() == 3).then(|| json!({ "frequency_hz": v[0], "impedance_ohms": v[1], "phase_deg": v[2] }))
                })
                .collect();
            Ok(json!({ "summary": summary, "points": points }).to_string())
        }
        "generator_sine_sweep" => {
            check(&["from_hz", "to_hz", "seconds", "impulse_response_ms", "highest_harmonic", "input_channel"], args)?;
            let get = |key: &str| args.get(key).map(text_of).transpose();
            let (from, to) = (get("from_hz")?.ok_or("from_hz")?, get("to_hz")?.ok_or("to_hz")?);
            let seconds = get("seconds")?.unwrap_or_else(|| "5".into());
            let gate = get("impulse_response_ms")?.unwrap_or_else(|| "100".into());
            let orders = get("highest_harmonic")?.unwrap_or_else(|| "5".into());
            let channel = get("input_channel")?.unwrap_or_else(|| "1".into());
            let summary =
                link.ask(&format!(":GENerator:ESS:RUN? {from},{to},{seconds},{gate},{orders},CH{channel}"))?;
            let data = link.ask(":GENerator:ESS:DATA?")?;
            let rows: Vec<Value> = data
                .split(';')
                .filter_map(|row| {
                    let v: Vec<&str> = row.split(',').collect();
                    let n = |i: usize| v.get(i).and_then(|x| x.parse::<f64>().ok());
                    let last = v.len().checked_sub(1)?;
                    let harmonics: Vec<Value> = (2..last).map(|i| json!(n(i))).collect();
                    Some(json!({
                        "frequency_hz": n(0)?,
                        "response_db": n(1)?,
                        "harmonics_db_from_2nd": harmonics,
                        "thd_percent": n(last),
                    }))
                })
                .collect();
            Ok(json!({ "summary": summary, "points": rows }).to_string())
        }
        "generator_tone_test" => {
            check(&["kind", "seconds", "input_channel", "from_hz", "to_hz", "per_octave", "spacing_hz"], args)?;
            let get = |key: &str| args.get(key).map(text_of).transpose();
            let kind = get("kind")?.ok_or("kind")?;
            let seconds = get("seconds")?.unwrap_or_else(|| "4".into());
            let channel = get("input_channel")?.unwrap_or_else(|| "1".into());
            let mut command = format!(":GENerator:TONes:RUN? {kind},{seconds},CH{channel}");
            if let (Some(from), Some(to)) = (get("from_hz")?, get("to_hz")?) {
                command += &format!(",{from},{to}");
                if let Some(x) = get("per_octave")? {
                    command += &format!(",{x}");
                    if let Some(spacing) = get("spacing_hz")? {
                        command += &format!(",{spacing}");
                    }
                }
            }
            let summary = link.ask(&command)?;
            let data = link.ask(":GENerator:TONes:DATA?")?;
            let rows: Vec<Value> = data
                .split(';')
                .filter_map(|row| {
                    let v: Vec<&str> = row.split(',').collect();
                    Some(json!({ "series": v.first()?, "frequency_hz": v.get(1)?.parse::<f64>().ok(), "value": v.get(2)?.parse::<f64>().ok() }))
                })
                .collect();
            Ok(json!({ "summary": summary, "rows": rows }).to_string())
        }
        "scope_command" => {
            check(&["commands"], args)?;
            let commands = args.get("commands").and_then(Value::as_str).ok_or("commands is a text")?;
            if commands.contains(['\n', '\r']) {
                return Err("separate commands with ;".into());
            }
            if commands.to_ascii_uppercase().contains("REAL") {
                return Err("this server reads text only: leave the waveform format ASCii".into());
            }
            let mut out = Vec::new();
            for command in commands.split(';').map(str::trim).filter(|c| !c.is_empty()) {
                let (answer, errors) = link.run(command)?;
                if !answer.is_empty() {
                    out.push(answer);
                }
                out.extend(errors.iter().map(|e| format!("error in {command}: {e}")));
            }
            Ok(if out.is_empty() { "done".into() } else { out.join("\n") })
        }
        _ => Err(format!("there is no tool {name:?}")),
    }
}

/// Answer one message; notifications get none.
fn answer(link: &mut Link, line: &str) -> Option<Value> {
    let fault = |id: Value, code: i32, message: &str| {
        Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }))
    };
    let Ok(message) = serde_json::from_str::<Value>(line) else { return fault(Value::Null, -32700, "not JSON") };
    // Answers to requests are not expected, since none are sent.
    let method = message.get("method")?.as_str().unwrap_or_default();
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[VERSIONS.len() - 1]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "ownoscope", "version": env!("CARGO_PKG_VERSION") },
            })
        }
        "ping" => json!({}),
        "tools/list" => tools(),
        "tools/call" => {
            let none = Map::new();
            let args = params["arguments"].as_object().unwrap_or(&none);
            let (text, failed) = match call(link, params["name"].as_str().unwrap_or_default(), args) {
                Ok(text) => (text, false),
                Err(e) => (e, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return fault(id, -32601, "unknown method"),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Serve until the input ends.
pub fn serve(mut link: Link, input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = answer(&mut link, &line) {
            writeln!(output, "{reply}").and_then(|_| output.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Server;

    fn talk(link: Link, messages: &[Value]) -> Vec<Value> {
        let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
        let mut output = Vec::new();
        serve(link, input.as_bytes(), &mut output).unwrap();
        String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn request(id: u32, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    fn tool(id: u32, name: &str, arguments: Value) -> Value {
        request(id, "tools/call", json!({ "name": name, "arguments": arguments }))
    }

    fn text(reply: &Value) -> (&str, bool) {
        (reply["result"]["content"][0]["text"].as_str().unwrap(), reply["result"]["isError"].as_bool().unwrap())
    }

    #[test]
    fn a_client_is_greeted_and_told_of_the_tools() {
        let replies = talk(
            Link::here(true),
            &[
                request(1, "initialize", json!({ "protocolVersion": "2025-03-26" })),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                request(2, "tools/list", json!({})),
                request(3, "resources/list", json!({})),
                request(4, "initialize", json!({ "protocolVersion": "1999-01-01" })),
            ],
        );
        assert_eq!(replies.len(), 4);
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-03-26");
        let tools = replies[1]["result"]["tools"].as_array().unwrap();
        assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object") && tools.len() == 11);
        assert_eq!(replies[2]["error"]["code"], -32601);
        assert_eq!(replies[3]["result"]["protocolVersion"], "2025-06-18");
        let mut out = Vec::new();
        serve(Link::here(true), "not json\n".as_bytes(), &mut out).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("-32700"));
    }

    fn session(link: Link) {
        let replies = talk(
            link,
            &[
                tool(
                    1,
                    "scope_configure",
                    json!({
                        "channels": [{ "channel": 1, "volts_per_div": 1.0 }, { "channel": 2, "on": false }],
                        "time_per_div_s": 5e-4,
                        "trigger": { "mode": "auto", "level": 1.6, "slope": "negative" },
                    }),
                ),
                tool(2, "scope_measure", json!({})),
                tool(3, "scope_waveform", json!({ "channel": 1, "max_points": 100 })),
                tool(4, "scope_configure", json!({ "time_per_div_s": "1;:STOP" })),
                tool(5, "scope_command", json!({ "commands": ":TIM:SCAL?;:NONE" })),
                tool(6, "scope_control", json!({ "action": "stop" })),
                tool(7, "scope_measure", json!({ "channel": 2 })),
            ],
        );
        let (status, failed) = text(&replies[0]);
        assert!(!failed && status.contains("\"time_per_div_s\":0.0005"), "{status}");
        let (measured, failed) = text(&replies[1]);
        let measured: Value = serde_json::from_str(measured).unwrap();
        assert!(!failed && (measured["CH1"]["Frequency"].as_f64().unwrap() - 1000.0).abs() < 5.0, "{measured}");
        assert!(measured.get("CH2").is_none());
        let wave: Value = serde_json::from_str(text(&replies[2]).0).unwrap();
        assert_eq!(wave["CH1"]["values"].as_array().unwrap().len(), 100);
        let span = wave["CH1"]["seconds_per_value"].as_f64().unwrap() * 100.0;
        assert!((span - 5e-3).abs() < 1e-5, "{span}");
        assert!(text(&replies[3]).1, "a value that holds a command is refused");
        let (said, _) = text(&replies[4]);
        assert!(said.starts_with("5e-4") && said.contains("error in :NONE"), "{said}");
        assert!(text(&replies[5]).0.contains("\"running\":false"));
        assert!(text(&replies[6]).1, "CH2 is off");
    }

    #[test]
    fn tools_set_and_read_the_scope_here() {
        session(Link::here(true));
    }

    #[test]
    fn tools_reach_a_scope_program_over_tcp() {
        let there = Session::start(Settings { source: SourcePref::Demo, ..Settings::default() });
        let server = Server::start(there.core.clone(), 0, false).unwrap();
        session(Link::there(&server.address.to_string()).unwrap());
        assert!(!there.core.settings().running);
    }

    /// Every command the tools can build is one the server knows.
    #[test]
    fn every_command_the_tools_build_is_known() {
        let mut link = Link::here(true);
        let all = json!({
            "channels": [
                { "channel": 1, "on": true, "volts_per_div": 1.0, "position_div": 0, "coupling": "DC", "probe": 10,
                  "invert": false },
                { "channel": 2, "on": true },
            ],
            "time_per_div_s": 1e-3, "trigger_position": 0.5, "acquire": "peak", "average": 1,
            "high_resolution_samples": 0,
            "trigger": { "source": 1, "mode": "auto", "type": "pulse", "slope": "positive", "level": 1.0,
                         "level2": 0.5, "width_is": "longer", "width_s": 1e-3, "holdoff_s": 1e-3 },
        });
        let mut commands = configure_commands(all.as_object().unwrap()).unwrap();
        for acquire in ["sample", "high_resolution"] {
            commands.extend(configure_commands(json!({ "acquire": acquire }).as_object().unwrap()).unwrap());
        }
        commands.extend(configure_commands(json!({ "trigger": { "level": 1 } }).as_object().unwrap()).unwrap());
        for command in &commands {
            let (_, errors) = link.run(command).unwrap();
            assert!(!errors.iter().any(|e| e.contains("unknown")), "{command}: {errors:?}");
        }
        // The other tools, by every way through them.
        for action in ["run", "stop", "single", "force", "auto_set", "reset"] {
            let args = json!({ "action": action });
            let said = call(&mut link, "scope_control", args.as_object().unwrap());
            assert!(!said.as_ref().is_err_and(|e| e.contains("unknown")), "{action}: {said:?}");
        }
        // The generator's tool, without a source to open.
        let set = json!({ "source": "jds6600", "shape": "triangle", "frequency_hz": 2500, "level": 3, "offset": 0 });
        let said = call(&mut link, "generator_set", set.as_object().unwrap()).unwrap();
        assert!(said.contains("\"shape\":\"TRI\"") && said.contains("\"output\":\"0\""), "{said}");
        let bad = json!({ "from_hz": 100, "to_hz": 10, "points_per_decade": 5 });
        let said = call(&mut link, "generator_sweep", bad.as_object().unwrap());
        assert!(said.is_err_and(|e| e.contains("sweep from")));
        link.ask(":RUN").unwrap();
        for tool in ["scope_status", "scope_measure", "scope_waveform"] {
            let said = call(&mut link, tool, &Map::new());
            assert!(!said.as_ref().is_err_and(|e| e.contains("unknown")), "{tool}: {said:?}");
        }
    }

    #[test]
    fn a_long_trace_keeps_its_spikes_when_reduced() {
        let mut d = vec![0.0; 1000];
        (d[503], d[507]) = (5.0, -2.0);
        let r = reduce(&d, 20);
        assert_eq!((r.len(), &r[10..12]), (20, &[5.0, -2.0][..]));
        assert_eq!(reduce(&d[..10], 20).len(), 10);
    }
}
