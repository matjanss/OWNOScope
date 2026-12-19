//! The test signal generator (`tools/siggen`) on its serial port: one command per
//! line, one answer line starting with OK or ERR.

use std::sync::Arc;
use std::time::Duration;

use super::{BurstKind, ModKind, Shape, Signal, Source, Step};
use crate::clock::{self, Clock};
use crate::link::{Fault, MessageLink};
use crate::transport;

const NAME: &str = "owonscope-siggen";
const BAUD: u32 = 115_200;
/// Stopping a long pattern is the slowest command.
const ANSWER: Duration = Duration::from_secs(6);

pub struct Generator<L = Box<dyn MessageLink>> {
    link: L,
    clock: Arc<dyn Clock>,
}

/// The only USB-serial adapter of the kind the generator board has, on Linux.
pub fn find_port() -> Result<String, String> {
    let ports: Vec<String> = std::fs::read_dir("/dev/serial/by-id")
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path().to_string_lossy().into_owned()))
        .filter(|p| p.contains("CP210"))
        .collect();
    match ports.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err("no signal generator found: give its serial port with --port".into()),
        _ => Err(format!("several serial adapters, choose one with --port: {}", ports.join(", "))),
    }
}

impl Generator {
    /// Open the generator on its serial port, found if `path` is empty.
    pub fn open(path: &str) -> Result<Self, String> {
        let path = if path.is_empty() { find_port()? } else { path.to_string() };
        // RTS and DTR reset ESP32 boards; the link releases them at once.
        let link = transport::open_serial(&path, BAUD, true, clock::system())?;
        let mut generator = Generator::new(Box::new(link) as Box<dyn MessageLink>, clock::system());
        generator.greet(Duration::from_secs(5))?;
        Ok(generator)
    }
}

impl<L: MessageLink> Generator<L> {
    pub fn new(link: L, clock: Arc<dyn Clock>) -> Self {
        Generator { link, clock }
    }

    /// Wait until the generator says who it is; it may still be starting.
    pub fn greet(&mut self, patience: Duration) -> Result<(), String> {
        let start = self.clock.now();
        let mut last = String::new();
        while self.clock.since(start) < patience {
            match self.exchange("id", Duration::from_millis(500)) {
                Ok(answer) if answer.starts_with(NAME) => return Ok(()),
                Ok(answer) => last = answer,
                Err(e) => last = e,
            }
        }
        Err(format!("this is not the signal generator ({last}): upload tools/siggen to the board"))
    }

    /// Send a command; the answer without its OK.
    pub fn command(&mut self, line: &str) -> Result<String, String> {
        self.exchange(line, ANSWER).map_err(|e| format!("generator, \"{line}\": {e}"))
    }

    fn exchange(&mut self, line: &str, patience: Duration) -> Result<String, String> {
        // Whatever is left over answers an earlier command.
        self.link.clear()?;
        self.link.send(line.as_bytes(), patience)?;
        let start = self.clock.now();
        loop {
            let left = patience.saturating_sub(self.clock.since(start));
            let message = match self.link.receive(left) {
                Ok(m) => m,
                Err(Fault::Timeout) => return Err("no answer".into()),
                Err(e) => return Err(e.to_string()),
            };
            let text = String::from_utf8_lossy(&message);
            let text = text.trim();
            if let Some(rest) = text.strip_prefix("OK") {
                return Ok(rest.trim().to_string());
            }
            if let Some(why) = text.strip_prefix("ERR") {
                return Err(why.trim().to_string());
            }
            // Anything else is chatter from starting up.
        }
    }
}

/// The number after `key=` in an answer (or `key~`, where the generator only knows it
/// roughly), ignoring a unit.
pub fn field(answer: &str, key: &str) -> Result<f64, String> {
    answer
        .split_whitespace()
        .find_map(|word| word.strip_prefix(key)?.strip_prefix(['=', '~']))
        .and_then(|v| v.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().ok())
        .ok_or_else(|| format!("no {key} in the generator's answer \"{answer}\""))
}

/// The test generator as a source on output 1. With `both` it puts the same on
/// output 2, `Signal::phase` ahead.
pub struct Swept<L = Box<dyn MessageLink>> {
    generator: Generator<L>,
    both: bool,
    /// What it was last given, so that a level can glide to the next.
    last: Option<Signal>,
}

impl<L> Swept<L> {
    pub fn new(generator: Generator<L>, both: bool) -> Self {
        Swept { generator, both, last: None }
    }
}

/// The fastest wave it makes sample by sample through its DAC.
pub const FASTEST_WAVE: f64 = 50e3;

/// The attenuation of the DAC's cosine nearest a level: it halves in four steps.
pub fn attenuation(level: f64) -> u32 {
    let down = 20.0 * (3.3 / level.max(0.01)).log10();
    ((down / 6.0).round().clamp(0.0, 3.0) as u32) * 6
}

/// Whether the pins themselves can make it: full size, about the middle, fast and sharp.
pub fn on_pins(s: &Signal) -> bool {
    matches!(s.shape, Shape::Square | Shape::Pulse)
        && s.level >= 3.25
        && (s.offset - 1.65).abs() < 0.05
        && !s.disturbed()
        && s.burst.is_none()
        && s.modulation.is_none()
}

/// A wave through the DAC on a channel.
fn wave_line(ch: u32, s: &Signal) -> String {
    // Thousandths are more than it has.
    let n = |v: f64| format!("{}", (v * 1000.0).round() / 1000.0);
    let (name, hz, vpp) = match s.shape {
        Shape::Sine => ("sine", s.hz, s.level),
        Shape::Square | Shape::Pulse => ("square", s.hz, s.level),
        Shape::Triangle => ("triangle", s.hz, s.level),
        Shape::RampUp => ("up", s.hz, s.level),
        Shape::RampDown => ("down", s.hz, s.level),
        _ => ("flat", 1.0, 0.0),
    };
    // A single edge is a shape of its own, whatever the signal's is.
    let edge = s.burst.is_some_and(|b| b.kind == BurstKind::Edge);
    let (name, hz, vpp) = if edge { ("step", 1.0, s.level) } else { (name, hz, vpp) };
    let mut line = format!("wave {ch} {name} {} {} offset={}", n(hz), n(vpp), n(s.offset));
    if name == "square" && (s.high_percent() - 50.0).abs() > 1e-9 {
        line += &format!(" duty={}", n(s.high_percent()));
    }
    if ch == 2 && s.shape.periodic() && s.phase != 0.0 {
        line += &format!(" phase={}", n(s.phase.rem_euclid(360.0)));
    }
    let noise = if s.shape == Shape::Noise { s.level / 2.0 } else { s.noise };
    if noise > 0.0 {
        line += &format!(" noise={}", n(noise));
    }
    if s.shape == Shape::PinkNoise {
        line += &format!(" pink={}", n(s.level / 2.0));
    }
    if s.hum > 0.0 {
        line += &format!(" hum={} humhz={}", n(s.hum), n(s.hum_hz));
    }
    if s.spike != 0.0 {
        line += &format!(" spike={} every={}ms", n(s.spike), n((s.every * 1000.0).max(1.0)));
    }
    if let Some(burst) = s.burst {
        let on = match burst.kind {
            BurstKind::Cycles => Some(format!(" burst={}", burst.cycles)),
            BurstKind::Gate => Some(format!(" gate={}us", n(burst.width * 1e6))),
            BurstKind::Edge => None,
        };
        if let Some(on) = on {
            line += &on;
            line += &format!(" period={}us", n(burst.period * 1e6));
            if burst.once {
                line += " once=1";
            }
        }
    }
    if let Some(m) = s.modulation {
        let (name, value) = match m.kind {
            ModKind::Am => ("am", format!(" depth={}", n(m.depth))),
            ModKind::Fm => ("fm", format!(" dev={}", n(m.deviation))),
            ModKind::Fsk => ("fsk", format!(" to={}", n(m.other))),
            ModKind::Psk => ("psk", format!(" shift={}", n(m.shift))),
            ModKind::Ask => ("ask", String::new()),
        };
        line += &format!(" mod={name} rate={}{value}", n(m.rate));
    }
    line
}

/// The lines that put out a signal on output 1, and on output 2 with `both`. The answer
/// to the last says the frequency.
pub fn lines(s: &Signal, both: bool) -> Vec<String> {
    // Output 2 first.
    let channels: &[u32] = if both { &[2, 1] } else { &[1] };
    let each = |f: &dyn Fn(u32) -> String| channels.iter().map(|&c| f(c)).collect::<Vec<_>>();
    if on_pins(s) {
        let duty = s.high_percent();
        let duty = if (duty - 50.0).abs() > 1e-9 { format!(" duty={duty:.3}") } else { String::new() };
        // `pair` starts both together; two squares would sit anyhow.
        return if both {
            // It delays output 2: a lead is a delay of the rest of the period.
            let late = (-s.phase).rem_euclid(360.0);
            let delay = if late > 0.0 { format!(" delay={:.0}ns", late / 360.0 * 1e9 / s.hz) } else { String::new() };
            vec![format!("pair {:.0}{duty}{delay}", s.hz)]
        } else {
            vec![format!("square 1 {:.0}{duty}", s.hz)]
        };
    }
    if s.burst.is_some() || s.modulation.is_some() {
        return each(&|c| wave_line(c, s));
    }
    match s.shape {
        Shape::Dc => each(&|c| format!("dc {c} {:.3}", s.offset)),
        Shape::Floating => each(&|c| format!("float {c}")),
        // Too fast for the DAC's waves: its cosine generator, whose size halves only.
        Shape::Sine if s.hz > FASTEST_WAVE => each(&|c| {
            let turned = if c == 2 && (s.phase.rem_euclid(360.0) - 180.0).abs() < 90.0 { " phase=180" } else { "" };
            format!("sine {c} {:.0} atten={}{turned}", s.hz, attenuation(s.level))
        }),
        _ => each(&|c| wave_line(c, s)),
    }
}

/// The lines that put out a sequence: the steps, then a wave on each output.
pub fn sequence_lines(s: &Signal, steps: &[Step], repeat: bool, both: bool) -> Vec<String> {
    let n = |v: f64| format!("{}", (v * 1000.0).round() / 1000.0);
    let mut lines = vec!["seq clear".to_string()];
    lines.extend(steps.iter().map(|p| format!("seq add {} {} {}ms", n(p.hz), n(p.level), n(p.dwell * 1000.0))));
    if let Some(first) = steps.first() {
        let signal = Signal { hz: first.hz, level: first.level, ..*s };
        let channels: &[u32] = if both { &[2, 1] } else { &[1] };
        let how = if repeat { "loop" } else { "once" };
        lines.extend(channels.iter().map(|&c| format!("{} seq={how}", wave_line(c, &signal))));
    }
    lines
}

impl<L: MessageLink> Source for Swept<L> {
    fn set(&mut self, s: &Signal) -> Result<f64, String> {
        let wave = |s: &Signal| {
            s.shape.periodic() && s.burst.is_none() && s.modulation.is_none() && !on_pins(s) && s.hz <= FASTEST_WAVE
        };
        // Only the level differs, and it is to glide there.
        let glides = s.glide > 0.0
            && wave(s)
            && self.last.is_some_and(|l| wave(&l) && Signal { level: s.level, glide: s.glide, ..l } == *s);
        let lines = if glides {
            let ms = (s.glide * 1000.0).round();
            let channels: &[u32] = if self.both { &[2, 1] } else { &[1] };
            channels.iter().map(|c| format!("ramp {c} {:.3} time={ms}ms", s.level)).collect()
        } else {
            lines(s, self.both)
        };
        self.last = None;
        let mut answer = String::new();
        for line in lines {
            answer = self.generator.command(&line)?;
        }
        self.last = Some(*s);
        // The cosine says about what it gives, a wave and the pins exactly.
        let edge = s.burst.is_some_and(|b| b.kind == BurstKind::Edge);
        Ok(if glides || edge || !s.shape.periodic() { s.hz } else { field(&answer, "hz")? })
    }

    fn off(&mut self) -> Result<(), String> {
        self.last = None;
        self.generator.command("off").map(drop)
    }

    fn pattern(&mut self, _signal: &Signal, pattern: &super::pattern::Pattern) -> Result<f64, String> {
        self.last = None;
        for line in pattern.lines()? {
            self.generator.command(&line)?;
        }
        Ok(pattern.hz())
    }

    fn fire(&mut self) -> Result<(), String> {
        self.generator.command("fire").map(drop)
    }

    fn sequence(&mut self, signal: &Signal, steps: &[Step], repeat: bool) -> Result<(), String> {
        self.last = None;
        for line in sequence_lines(signal, steps, repeat, self.both) {
            self.generator.command(&line)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake;
    use super::*;
    use crate::clock::Stepping;
    use crate::lock::Locked;

    fn fake(replies: &[&'static str]) -> (Generator<impl MessageLink>, fake::Sent) {
        // The generator and its link go by the same clock.
        let clock = Stepping::new(0.0);
        let (link, sent) = fake::link(replies, false, clock.clone());
        (Generator::new(link, clock), sent)
    }

    #[test]
    fn answers_are_found_among_start_up_chatter() {
        let (mut g, sent) = fake(&["rst:0x1 (POWERON)\r\nREADY owonscope-siggen 1\r\nOK owonscope-siggen 1\r\n"]);
        g.greet(Duration::from_secs(1)).unwrap();
        assert_eq!(*sent.locked(), ["id\n"]);
        let (mut g, _) = fake(&["OK CH1 square hz=1000.0000 duty=50.0000\r\n", "ERR 0 to 3.3 V\r\n"]);
        assert_eq!(g.command("square 1 1000").unwrap(), "CH1 square hz=1000.0000 duty=50.0000");
        assert!(g.command("dc 1 9").unwrap_err().ends_with("0 to 3.3 V"));
    }

    #[test]
    fn another_program_on_the_board_is_noticed() {
        let (mut g, _) = fake(&["{\"error\":\"unknown\"}\r\n"]);
        let e = g.greet(Duration::from_millis(600)).unwrap_err();
        assert!(e.contains("upload tools/siggen"), "{e}");
    }

    #[test]
    fn numbers_are_read_from_answers() {
        let a = "pair hz=1000.0000 duty=50.0000 delay=100006.1ns";
        assert_eq!(field(a, "hz").unwrap(), 1000.0);
        assert_eq!(field(a, "delay").unwrap(), 100006.1);
        assert_eq!(field("length=5833333ns changes=30", "length").unwrap(), 5833333.0);
        assert!(field(a, "period").is_err());
        assert_eq!(field("CH1 sine hz~200 atten=0", "hz").unwrap(), 200.0);
    }

    #[test]
    fn the_test_generator_takes_the_nearest_attenuation() {
        assert_eq!([3.3, 2.0, 1.6, 0.9, 0.4, 0.01].map(attenuation), [0, 6, 6, 12, 18, 18]);
    }

    fn signal(shape: Shape, hz: f64, level: f64) -> Signal {
        Signal { shape, hz, level, offset: 1.65, ..Signal::default() }
    }

    #[test]
    fn a_source_sets_one_output_or_both() {
        let (generator, sent) =
            fake(&["OK CH1 wave hz=200.00\r\n", "OK CH2 wave\r\n", "OK CH1 wave hz=500.00\r\n", "OK off\r\n"]);
        let mut s = Swept::new(generator, false);
        assert_eq!(s.set(&signal(Shape::Sine, 200.0, 1.6)).unwrap(), 200.0);
        s.both = true;
        assert_eq!(s.set(&signal(Shape::Sine, 500.0, 3.3)).unwrap(), 500.0);
        s.off().unwrap();
        assert_eq!(
            *sent.locked(),
            [
                "wave 1 sine 200 1.6 offset=1.65\n",
                "wave 2 sine 500 3.3 offset=1.65\n",
                "wave 1 sine 500 3.3 offset=1.65\n",
                "off\n"
            ]
        );
    }

    #[test]
    fn a_signal_goes_to_the_pins_or_the_dac() {
        let one = |s: &Signal| lines(s, false).join("; ");
        let both = |s: &Signal| lines(s, true).join("; ");
        let square = signal(Shape::Square, 1000.0, 3.3);
        assert_eq!(one(&square), "square 1 1000");
        assert_eq!(both(&square), "pair 1000");
        assert_eq!(both(&Signal { phase: 90.0, duty: 20.0, ..square }), "pair 1000 duty=20.000 delay=750000ns");
        assert_eq!(one(&Signal { shape: Shape::Pulse, width: 100e-6, ..square }), "square 1 1000 duty=10.000");
        assert_eq!(one(&Signal { level: 1.0, duty: 20.0, ..square }), "wave 1 square 1000 1 offset=1.65 duty=20");
        assert_eq!(one(&signal(Shape::Sine, 60e3, 1.6)), "sine 1 60000 atten=6");
        assert_eq!(
            both(&Signal { phase: 90.0, ..signal(Shape::Triangle, 100.0, 2.0) }),
            "wave 2 triangle 100 2 offset=1.65 phase=90; wave 1 triangle 100 2 offset=1.65"
        );
        assert_eq!(one(&signal(Shape::RampDown, 100.0, 2.0)), "wave 1 down 100 2 offset=1.65");
        assert_eq!(one(&signal(Shape::Dc, 100.0, 2.0)), "dc 1 1.650");
        assert_eq!(one(&signal(Shape::Noise, 100.0, 1.0)), "wave 1 flat 1 0 offset=1.65 noise=0.5");
        assert_eq!(one(&signal(Shape::PinkNoise, 100.0, 1.0)), "wave 1 flat 1 0 offset=1.65 pink=0.5");
        assert_eq!(both(&signal(Shape::Floating, 100.0, 1.0)), "float 2; float 1");
        let added = Signal { noise: 0.1, hum: 0.2, spike: 0.5, every: 0.01, ..signal(Shape::Sine, 100.0, 1.0) };
        assert_eq!(one(&added), "wave 1 sine 100 1 offset=1.65 noise=0.1 hum=0.2 humhz=50 spike=0.5 every=10ms");
    }

    #[test]
    fn bursts_and_edges_come_from_the_dac() {
        let one = |s: &Signal| lines(s, false).join("; ");
        let with = |burst| Signal { burst: Some(burst), ..signal(Shape::Square, 1000.0, 3.3) };
        let burst = super::super::Burst::default();
        assert_eq!(one(&with(burst)), "wave 1 square 1000 3.3 offset=1.65 burst=5 period=10000us");
        let gate = super::super::Burst { kind: BurstKind::Gate, once: true, ..burst };
        assert_eq!(one(&with(gate)), "wave 1 square 1000 3.3 offset=1.65 gate=2000us period=10000us once=1");
        let edge = super::super::Burst { kind: BurstKind::Edge, ..burst };
        assert_eq!(one(&with(edge)), "wave 1 step 1 3.3 offset=1.65");
    }

    #[test]
    fn modulation_comes_from_the_dac() {
        use super::super::Modulation;
        let one = |kind| {
            let m = Modulation { kind, ..Modulation::default() };
            lines(&Signal { modulation: Some(m), ..signal(Shape::Sine, 1000.0, 2.0) }, false).join("; ")
        };
        let head = "wave 1 sine 1000 2 offset=1.65 mod=";
        assert_eq!(one(ModKind::Am), format!("{head}am rate=100 depth=50"));
        assert_eq!(one(ModKind::Fm), format!("{head}fm rate=100 dev=200"));
        assert_eq!(one(ModKind::Fsk), format!("{head}fsk rate=100 to=2000"));
        assert_eq!(one(ModKind::Psk), format!("{head}psk rate=100 shift=180"));
        assert_eq!(one(ModKind::Ask), format!("{head}ask rate=100"));
    }

    #[test]
    fn a_sequence_is_listed_and_then_played() {
        let steps = [Step { hz: 500.0, level: 2.0, dwell: 0.25 }, Step { hz: 2000.0, level: 1.0, dwell: 0.001 }];
        let signal = signal(Shape::Square, 1000.0, 3.3);
        assert_eq!(
            sequence_lines(&signal, &steps, true, true),
            [
                "seq clear",
                "seq add 500 2 250ms",
                "seq add 2000 1 1ms",
                "wave 2 square 500 2 offset=1.65 seq=loop",
                "wave 1 square 500 2 offset=1.65 seq=loop",
            ]
        );
    }

    #[test]
    fn a_level_glides_when_nothing_else_changes() {
        let (generator, sent) = fake(&["OK wave hz=100.00\r\n", "OK CH1 ramp\r\n", "OK wave hz=200.00\r\n"]);
        let mut s = Swept::new(generator, false);
        let first = Signal { glide: 0.5, ..signal(Shape::Sine, 100.0, 1.0) };
        s.set(&first).unwrap();
        assert_eq!(s.set(&Signal { level: 2.0, ..first }).unwrap(), 100.0);
        s.set(&Signal { level: 2.0, hz: 200.0, ..first }).unwrap();
        assert_eq!(sent.locked()[1], "ramp 1 2.000 time=500ms\n");
        assert!(sent.locked()[2].starts_with("wave 1 sine 200"));
    }
}
