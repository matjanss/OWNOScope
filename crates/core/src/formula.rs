//! Math expressions across the channels, such as `ch1 * 2.5 - ch2`, `diff(ch1)`,
//! `int(ch1 * ch2)` or `ch1 xor ch2`. Pure, tested.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::decode::{self, Threshold};
use crate::settings::MAX_CHANNELS;

/// Longest expression, in bytes.
pub const BYTES: usize = 80;

/// An expression and the scale of its trace. Kept in place, so that the math choice
/// stays a plain value that is cheap to copy.
#[derive(Clone, Copy, PartialEq)]
pub struct Formula {
    bytes: [u8; BYTES],
    len: u8,
    /// Units per division; 0 fits the scale to the values.
    pub per_div: f64,
}

impl Default for Formula {
    fn default() -> Self {
        Formula::new("ch1 - ch2")
    }
}

impl Formula {
    /// As much of a text as fits, without line breaks, scaled to fit.
    pub fn new(text: &str) -> Formula {
        let mut f = Formula { bytes: [0; BYTES], len: 0, per_div: 0.0 };
        for c in text.chars().filter(|c| !c.is_control()) {
            let at = f.len as usize;
            if at + c.len_utf8() > BYTES {
                break;
            }
            c.encode_utf8(&mut f.bytes[at..]);
            f.len += c.len_utf8() as u8;
        }
        f
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or_default()
    }

    /// The channels the expression reads; none where it cannot be understood.
    pub fn sources(&self) -> [bool; MAX_CHANNELS] {
        let mut used = [false; MAX_CHANNELS];
        if let Ok(e) = parse(self.text()) {
            e.channels(&mut used);
        }
        used
    }
}

impl std::fmt::Debug for Formula {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} at {}/div", self.text(), self.per_div)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    text: String,
    per_div: f64,
}

impl Default for Stored {
    fn default() -> Self {
        Stored { text: Formula::default().text().into(), per_div: 0.0 }
    }
}

impl Serialize for Formula {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        Stored { text: self.text().into(), per_div: self.per_div }.serialize(out)
    }
}

impl<'de> Deserialize<'de> for Formula {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let s = Stored::deserialize(from)?;
        let per_div = if s.per_div.is_finite() { s.per_div.max(0.0) } else { 0.0 };
        Ok(Formula { per_div, ..Formula::new(&s.text) })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Less,
    Greater,
    And,
    Or,
    Xor,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Function {
    Abs,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Min,
    Max,
    Diff,
    Int,
    Smooth,
    Mean,
    Logic,
}

/// Names, and the fewest and most arguments.
const FUNCTIONS: [(&str, Function, usize, usize); 12] = [
    ("abs", Function::Abs, 1, 1),
    ("sqrt", Function::Sqrt, 1, 1),
    ("exp", Function::Exp, 1, 1),
    ("ln", Function::Ln, 1, 1),
    ("log10", Function::Log10, 1, 1),
    ("min", Function::Min, 2, 2),
    ("max", Function::Max, 2, 2),
    ("diff", Function::Diff, 1, 1),
    ("int", Function::Int, 1, 1),
    ("smooth", Function::Smooth, 2, 2),
    ("mean", Function::Mean, 1, 1),
    ("logic", Function::Logic, 1, 2),
];

#[derive(Debug)]
pub enum Expr {
    Number(f64),
    Channel(usize),
    /// Seconds from the trigger point.
    Time,
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Call(Function, Vec<Expr>),
}

impl Expr {
    fn channels(&self, used: &mut [bool; MAX_CHANNELS]) {
        match self {
            Expr::Channel(c) => used[*c] = true,
            Expr::Negate(a) | Expr::Not(a) => a.channels(used),
            Expr::Binary(_, a, b) => {
                a.channels(used);
                b.channels(used);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| a.channels(used)),
            Expr::Number(_) | Expr::Time => {}
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Token {
    Number(f64),
    Word(String),
    Symbol(char),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            // An exponent, as in 1e-3.
            if i + 1 < chars.len()
                && matches!(chars[i], 'e' | 'E')
                && (chars[i + 1].is_ascii_digit() || matches!(chars[i + 1], '+' | '-'))
            {
                i += 2;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let number: String = chars[start..i].iter().collect();
            let mut value: f64 = number.parse().map_err(|_| format!("\"{number}\" is not a number"))?;
            // A prefix such as k or u, when no further letter follows.
            let alone = chars.get(i + 1).is_none_or(|c| !c.is_alphanumeric());
            let factor = match chars.get(i) {
                Some('p') => Some(1e-12),
                Some('n') => Some(1e-9),
                Some('u' | 'µ') => Some(1e-6),
                Some('m') => Some(1e-3),
                Some('k') => Some(1e3),
                Some('M') => Some(1e6),
                Some('G') => Some(1e9),
                _ => None,
            };
            if let Some(f) = factor.filter(|_| alone) {
                value *= f;
                i += 1;
            }
            out.push(Token::Number(value));
        } else if c.is_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_alphanumeric() {
                i += 1;
            }
            out.push(Token::Word(chars[start..i].iter().collect::<String>().to_lowercase()));
        } else {
            let c = match c {
                '×' => '*',
                '÷' => '/',
                '−' => '-',
                c if "+-*/^()<>&|,".contains(c) => c,
                c => return Err(format!("\"{c}\" is not understood")),
            };
            out.push(Token::Symbol(c));
            i += 1;
        }
    }
    Ok(out)
}

/// Deepest nesting, so that no input can exhaust the stack.
const DEPTH: usize = 40;

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

/// Binary operators from the loosest to the tightest binding.
const LEVELS: [&[(&str, Op)]; 6] = [
    &[("or", Op::Or), ("|", Op::Or)],
    &[("xor", Op::Xor)],
    &[("and", Op::And), ("&", Op::And)],
    &[("<", Op::Less), (">", Op::Greater)],
    &[("+", Op::Add), ("-", Op::Sub)],
    &[("*", Op::Mul), ("/", Op::Div)],
];

impl Parser {
    fn peek_is(&self, what: &str) -> bool {
        match self.tokens.get(self.at) {
            Some(Token::Word(w)) => w == what,
            Some(Token::Symbol(c)) => what.chars().eq(std::iter::once(*c)),
            _ => false,
        }
    }

    fn eat(&mut self, what: &str) -> bool {
        let found = self.peek_is(what);
        self.at += found as usize;
        found
    }

    fn level(&mut self, level: usize) -> Result<Expr, String> {
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut left = self.level(level + 1)?;
        let mut chain = 0;
        while let Some(&(_, op)) = LEVELS[level].iter().find(|(name, _)| self.peek_is(name)) {
            self.at += 1;
            chain += 1;
            if chain > DEPTH {
                return Err("too long a chain".into());
            }
            let right = self.level(level + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err("nested too deeply".into());
        }
        let e = if self.eat("-") {
            Expr::Negate(Box::new(self.unary()?))
        } else if self.eat("not") {
            Expr::Not(Box::new(self.unary()?))
        } else {
            let base = self.atom()?;
            if self.eat("^") { Expr::Binary(Op::Pow, Box::new(base), Box::new(self.unary()?)) } else { base }
        };
        self.depth -= 1;
        Ok(e)
    }

    fn atom(&mut self) -> Result<Expr, String> {
        let token = self.tokens.get(self.at).cloned().ok_or("something is missing at the end")?;
        self.at += 1;
        match token {
            Token::Number(v) => Ok(Expr::Number(v)),
            Token::Symbol('(') => {
                let e = self.level(0)?;
                if !self.eat(")") {
                    return Err("a \")\" is missing".into());
                }
                Ok(e)
            }
            Token::Symbol(c) => Err(format!("\"{c}\" is out of place")),
            Token::Word(w) => match w.as_str() {
                "ch1" => Ok(Expr::Channel(0)),
                "ch2" => Ok(Expr::Channel(1)),
                "ch3" => Ok(Expr::Channel(2)),
                "ch4" => Ok(Expr::Channel(3)),
                "t" => Ok(Expr::Time),
                "pi" => Ok(Expr::Number(std::f64::consts::PI)),
                name => {
                    let &(_, f, least, most) = FUNCTIONS
                        .iter()
                        .find(|(n, ..)| *n == name)
                        .ok_or_else(|| format!("\"{name}\" is not known"))?;
                    if !self.eat("(") {
                        return Err(format!("{name} needs \"(\""));
                    }
                    let mut args = vec![self.level(0)?];
                    while self.eat(",") {
                        args.push(self.level(0)?);
                    }
                    if !self.eat(")") {
                        return Err("a \")\" is missing".into());
                    }
                    if !(least..=most).contains(&args.len()) {
                        return Err(format!(
                            "{name} takes {least}{}",
                            if most > least { format!(" or {most} values") } else { " value(s)".into() }
                        ));
                    }
                    Ok(Expr::Call(f, args))
                }
            },
        }
    }
}

pub fn parse(text: &str) -> Result<Expr, String> {
    let mut p = Parser { tokens: tokens(text)?, at: 0, depth: 0 };
    if p.tokens.is_empty() {
        return Err("type an expression".into());
    }
    let e = p.level(0)?;
    match p.tokens.get(p.at) {
        None => Ok(e),
        Some(Token::Number(v)) => Err(format!("{v} is out of place")),
        Some(Token::Word(w)) => Err(format!("\"{w}\" is out of place")),
        Some(Token::Symbol(c)) => Err(format!("\"{c}\" is out of place")),
    }
}

/// Powers of volts, amps and seconds; `None` where they cannot be told.
type Dim = Option<[i8; 3]>;

const NO_DIM: Dim = Some([0, 0, 0]);

/// The name of a unit, empty where there is none to give.
fn unit_name(d: Dim) -> &'static str {
    match d {
        Some([1, 0, 0]) => "V",
        Some([0, 1, 0]) => "A",
        Some([0, 0, 1]) => "s",
        Some([1, 1, 0]) => "W",
        Some([2, 0, 0]) => "V²",
        Some([0, 2, 0]) => "A²",
        Some([1, -1, 0]) => "Ω",
        Some([-1, 1, 0]) => "S",
        Some([1, 0, -1]) => "V/s",
        Some([0, 1, -1]) => "A/s",
        Some([1, 0, 1]) => "Vs",
        Some([0, 1, 1]) => "As",
        Some([1, 1, 1]) => "J",
        _ => "",
    }
}

/// What a part of an expression comes to: one number or a value for every sample.
#[derive(Clone)]
struct Value {
    /// One value stands for all samples.
    data: Vec<f32>,
    dim: Dim,
    /// Only 0 and 1.
    logic: bool,
    /// A bare number typed in, which takes on the unit of what it is added to.
    bare: bool,
}

impl Value {
    fn number(v: f64) -> Value {
        Value { data: vec![v as f32], dim: NO_DIM, logic: false, bare: true }
    }

    fn at(&self, i: usize) -> f32 {
        self.data[if self.data.len() == 1 { 0 } else { i }]
    }

    fn map(mut self, f: impl Fn(f32) -> f32) -> Value {
        self.data.iter_mut().for_each(|v| *v = f(*v));
        (self.logic, self.bare) = (false, false);
        self
    }

    /// As a wave of `n` samples.
    fn spread(mut self, n: usize) -> Value {
        if self.data.len() == 1 {
            self.data = vec![self.data[0]; n];
        }
        self
    }
}

/// The channels as an expression sees them.
pub struct Inputs<'a> {
    pub ch: [Option<&'a [f32]>; MAX_CHANNELS],
    /// "V" or "A".
    pub units: [&'static str; MAX_CHANNELS],
    /// Smallest swing of each channel that counts as a signal.
    pub min_swing: [f64; MAX_CHANNELS],
    pub t0: f64,
    pub dt: f64,
}

/// The result of an expression.
pub struct Wave {
    /// NaN where there is no value.
    pub data: Vec<f32>,
    pub unit: &'static str,
    pub logic: bool,
}

/// A value as 0 and 1. Without a level the threshold follows the signal; what hardly
/// changes is compared with the usual logic level.
fn to_logic(v: Value, level: Option<f64>, min_swing: f64) -> Value {
    if v.logic && level.is_none() {
        return v;
    }
    let (lo, hi) =
        v.data.iter().filter(|x| x.is_finite()).fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let swing = (hi - lo).max(0.0) as f64;
    let threshold = match level {
        Some(level) => Threshold { manual: true, level, hysteresis: swing * 0.05 },
        None if swing >= min_swing && swing > 0.0 => Threshold::default(),
        None => Threshold { manual: true, level: Threshold::default().level, hysteresis: 0.0 },
    };
    let levels = decode::digitize(&v.data, &threshold, min_swing).map(|l| l.levels).unwrap_or_default();
    let data = levels.into_iter().map(|h| h as u8 as f32).collect();
    Value { data, dim: NO_DIM, logic: true, bare: false }
}

impl Expr {
    /// The smallest swing of what this reads: a channel's own, otherwise none.
    fn min_swing(&self, input: &Inputs) -> f64 {
        match self {
            Expr::Channel(c) => input.min_swing[*c],
            _ => 0.0,
        }
    }

    fn value(&self, input: &Inputs, n: usize) -> Result<Value, String> {
        Ok(match self {
            Expr::Number(v) => Value::number(*v),
            Expr::Channel(c) => {
                let d = input.ch[*c].ok_or_else(|| format!("CH{} is off", c + 1))?;
                let dim = Some(if input.units[*c] == "A" { [0, 1, 0] } else { [1, 0, 0] });
                Value { data: d[..n].to_vec(), dim, logic: false, bare: false }
            }
            Expr::Time => {
                let data = (0..n).map(|i| (input.t0 + i as f64 * input.dt) as f32).collect();
                Value { data, dim: Some([0, 0, 1]), logic: false, bare: false }
            }
            Expr::Negate(a) => a.value(input, n)?.map(|v| -v),
            Expr::Not(a) => {
                let mut v = to_logic(a.value(input, n)?, None, a.min_swing(input));
                v.data.iter_mut().for_each(|v| *v = 1.0 - *v);
                v
            }
            Expr::Binary(op, a, b) => {
                let (mut x, mut y) = (a.value(input, n)?, b.value(input, n)?);
                if matches!(op, Op::And | Op::Or | Op::Xor) {
                    x = to_logic(x, None, a.min_swing(input));
                    y = to_logic(y, None, b.min_swing(input));
                }
                combine(*op, x, y)
            }
            Expr::Call(f, args) => {
                let mut values = args.iter().map(|a| a.value(input, n));
                let first = values.next().ok_or("a value is missing")??;
                let second = values.next().transpose()?;
                match f {
                    Function::Abs => first.map(f32::abs),
                    Function::Sqrt => {
                        let dim = first.dim.filter(|d| d.iter().all(|p| p % 2 == 0)).map(|d| d.map(|p| p / 2));
                        Value { dim, ..first.map(f32::sqrt) }
                    }
                    Function::Exp => Value { dim: NO_DIM, ..first.map(f32::exp) },
                    Function::Ln => Value { dim: NO_DIM, ..first.map(f32::ln) },
                    Function::Log10 => Value { dim: NO_DIM, ..first.map(f32::log10) },
                    Function::Min | Function::Max => {
                        let other = second.ok_or("a value is missing")?;
                        let smaller = *f == Function::Min;
                        let dim = sum_dim(&first, &other);
                        let len = first.data.len().max(other.data.len());
                        let data = (0..len)
                            .map(|i| {
                                let (a, b) = (first.at(i), other.at(i));
                                if smaller { a.min(b) } else { a.max(b) }
                            })
                            .collect();
                        Value { data, dim, logic: false, bare: false }
                    }
                    Function::Diff => {
                        let v = first.spread(n);
                        let d = &v.data;
                        let data = (0..n)
                            .map(|i| {
                                let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
                                ((d[b] - d[a]) as f64 / ((b - a).max(1) as f64 * input.dt)) as f32
                            })
                            .collect();
                        let dim = v.dim.map(|d| [d[0], d[1], d[2] - 1]);
                        Value { data, dim, logic: false, bare: false }
                    }
                    Function::Int => {
                        let v = first.spread(n);
                        let (mut sum, mut last) = (0.0f64, None::<f32>);
                        // From the first sample; a gap adds nothing.
                        let data = v
                            .data
                            .iter()
                            .map(|&x| {
                                if let Some(before) = last.filter(|b| b.is_finite() && x.is_finite()) {
                                    sum += 0.5 * (before + x) as f64 * input.dt;
                                }
                                last = Some(x);
                                sum as f32
                            })
                            .collect();
                        let dim = v.dim.map(|d| [d[0], d[1], d[2] + 1]);
                        Value { data, dim, logic: false, bare: false }
                    }
                    Function::Smooth => {
                        let width = second.map_or(1.0, |w| w.at(0)).clamp(1.0, n as f32) as usize;
                        let mut v = first.spread(n);
                        crate::processing::smooth(&mut v.data, width);
                        (v.logic, v.bare) = (false, false);
                        v
                    }
                    Function::Mean => {
                        let finite = first.data.iter().filter(|v| v.is_finite());
                        let (sum, count) = finite.fold((0.0f64, 0), |(s, c), &v| (s + v as f64, c + 1));
                        let mean = (sum / count.max(1) as f64) as f32;
                        Value { data: vec![mean], dim: first.dim, logic: false, bare: false }
                    }
                    Function::Logic => {
                        let level = second.map(|v| v.at(0) as f64);
                        let swing = args[0].min_swing(input);
                        to_logic(first.spread(n), level, swing)
                    }
                }
            }
        })
    }
}

/// The unit of a sum: a bare number takes on the other's.
fn sum_dim(a: &Value, b: &Value) -> Dim {
    match (a.bare, b.bare) {
        (true, false) => b.dim,
        (false, true) => a.dim,
        _ => a.dim.filter(|d| b.dim == Some(*d)),
    }
}

fn combine(op: Op, a: Value, b: Value) -> Value {
    let len = a.data.len().max(b.data.len());
    let truth = |v: bool| v as u8 as f32;
    let data: Vec<f32> = (0..len)
        .map(|i| {
            let (x, y) = (a.at(i), b.at(i));
            match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                // No value at a division by nothing.
                Op::Div => Some(x / y).filter(|q| q.is_finite()).unwrap_or(f32::NAN),
                Op::Pow => x.powf(y),
                Op::Less => truth(x < y),
                Op::Greater => truth(x > y),
                Op::And => truth(x > 0.5 && y > 0.5),
                Op::Or => truth(x > 0.5 || y > 0.5),
                Op::Xor => truth((x > 0.5) != (y > 0.5)),
            }
        })
        .collect();
    let pair = |f: fn(i8, i8) -> i8| a.dim.zip(b.dim).map(|(p, q)| [f(p[0], q[0]), f(p[1], q[1]), f(p[2], q[2])]);
    let dim = match op {
        Op::Add | Op::Sub => sum_dim(&a, &b),
        Op::Mul => pair(|x, y| x.saturating_add(y)),
        Op::Div => pair(|x, y| x.saturating_sub(y)),
        Op::Pow => {
            let n = b.data[0];
            let whole = b.data.len() == 1 && n.fract() == 0.0 && n.abs() <= 4.0;
            if whole { a.dim.map(|d| d.map(|p| p.saturating_mul(n as i8))) } else { a.dim.filter(|d| *d == [0; 3]) }
        }
        _ => NO_DIM,
    };
    let logic = matches!(op, Op::Less | Op::Greater | Op::And | Op::Or | Op::Xor);
    Value { data, dim, logic, bare: a.bare && b.bare }
}

/// Work out an expression over the channels.
pub fn evaluate(e: &Expr, input: &Inputs) -> Result<Wave, String> {
    let mut used = [false; MAX_CHANNELS];
    e.channels(&mut used);
    // Without a channel the length is that of whichever there is.
    let lengths = (0..MAX_CHANNELS)
        .filter(|&c| used[c] || used == [false; MAX_CHANNELS])
        .filter_map(|c| input.ch[c].map(<[f32]>::len));
    let n = lengths.min().unwrap_or(0);
    if n == 0 {
        let off = (0..MAX_CHANNELS).find(|&c| used[c] && input.ch[c].is_none());
        return Err(off.map_or("no samples".into(), |c| format!("CH{} is off", c + 1)));
    }
    let v = e.value(input, n)?.spread(n);
    let unit = unit_name(v.dim);
    Ok(Wave { data: v.data, unit, logic: v.logic })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, a: &[f32], b: &[f32]) -> Result<Wave, String> {
        let ch = [Some(a), Some(b), None, None];
        let input = Inputs { ch, units: ["V", "A", "V", "V"], min_swing: [0.3; 4], t0: -1.0, dt: 0.5 };
        evaluate(&parse(text)?, &input)
    }

    fn values(text: &str) -> Vec<f32> {
        run(text, &[1.0, 2.0, 4.0], &[2.0, 0.0, -1.0]).unwrap().data
    }

    #[test]
    fn arithmetic_binds_as_usual() {
        assert_eq!(values("ch1 + ch2 * 2"), [5.0, 2.0, 2.0]);
        assert_eq!(values("(ch1 + ch2) * 2"), [6.0, 4.0, 6.0]);
        assert_eq!(values("-ch1^2"), [-1.0, -4.0, -16.0]);
        assert_eq!(values("2.5 * ch1 - 1"), [1.5, 4.0, 9.0]);
        assert_eq!(values("CH1 × 1k ÷ 500"), [2.0, 4.0, 8.0]);
        assert_eq!(values("max(ch1, 3) + min(ch2, 0)"), [3.0, 3.0, 3.0]);
        assert_eq!(values("abs(ch2) + sqrt(ch1 * ch1)"), [3.0, 2.0, 5.0]);
        assert_eq!(values("t"), [-1.0, -0.5, 0.0]);
        assert_eq!(values("2m + 1e3 * 1u"), [0.003, 0.003, 0.003]);
        let q = values("ch1 / ch2");
        assert!(q[1].is_nan() && q[0] == 0.5);
    }

    #[test]
    fn calculus_over_the_samples() {
        // Samples 0.5 s apart.
        assert_eq!(values("diff(ch1)"), [2.0, 3.0, 4.0]);
        assert_eq!(values("int(ch1)"), [0.0, 0.75, 2.25]);
        assert_eq!(values("mean(ch1) - ch1")[0], 7.0 / 3.0 - 1.0);
        assert_eq!(values("diff(5)"), [0.0, 0.0, 0.0]);
        assert_eq!(values("smooth(ch1, 3)")[1], 7.0 / 3.0);
    }

    #[test]
    fn logic_levels_and_their_combinations() {
        let a = [0.0, 3.3, 0.0, 3.3];
        let b = [0.0, 0.0, 3.3, 3.3];
        let of = |text| run(text, &a, &b).unwrap();
        assert_eq!(of("ch1 and ch2").data, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(of("ch1 | ch2").data, [0.0, 1.0, 1.0, 1.0]);
        assert_eq!(of("ch1 xor ch2").data, [0.0, 1.0, 1.0, 0.0]);
        assert_eq!(of("not ch1 & ch2").data, [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(of("ch1 > 1.6").data, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(of("logic(ch1, 4)").data, [0.0; 4]);
        assert!(of("ch1 xor ch2").logic && of("ch1 xor ch2").unit.is_empty());
        // A line that never changes is compared with the usual level, not with itself.
        let flat = [3.3, 3.31, 3.3, 3.32];
        assert_eq!(run("logic(ch1)", &flat, &b).unwrap().data, [1.0; 4]);
    }

    #[test]
    fn units_follow_the_operations() {
        let unit = |text| run(text, &[1.0, 2.0], &[1.0, 2.0]).unwrap().unit;
        assert_eq!(unit("ch1"), "V");
        assert_eq!(unit("ch1 * 2 + 1"), "V");
        assert_eq!(unit("ch1 * ch2"), "W");
        assert_eq!(unit("int(ch1 * ch2)"), "J");
        assert_eq!(unit("ch1 / ch2"), "Ω");
        assert_eq!(unit("diff(ch1)"), "V/s");
        assert_eq!(unit("ch1^2"), "V²");
        assert_eq!(unit("sqrt(ch1^2)"), "V");
        assert_eq!(unit("ch1 + ch2"), "");
        assert_eq!(unit("ch1 - mean(ch1)"), "V");
        assert_eq!(unit("ch1 / ch1"), "");
    }

    #[test]
    fn mistakes_are_named_and_nothing_overflows() {
        for (text, part) in [
            ("", "type"),
            ("ch1 +", "missing"),
            ("ch5", "not known"),
            ("(ch1", "\")\""),
            ("ch1 ch2", "out of place"),
            ("ch1 $ 2", "not understood"),
            ("diff(ch1, 2)", "takes"),
            ("diff ch1", "needs"),
            ("1.2.3", "not a number"),
        ] {
            let e = parse(text).unwrap_err();
            assert!(e.contains(part), "{text}: {e}");
        }
        assert!(parse(&"(".repeat(80)).is_err());
        assert!(parse(&"-".repeat(80)).is_err());
        let ch = [Some(&[1.0f32][..]), None, Some(&[2.0]), None];
        let input = Inputs { ch, units: ["V"; 4], min_swing: [0.1; 4], t0: 0.0, dt: 1.0 };
        assert_eq!(evaluate(&parse("ch1 + ch2").unwrap(), &input).err().unwrap(), "CH2 is off");
        assert_eq!(evaluate(&parse("ch1").unwrap(), &input).unwrap().data, [1.0]);
        assert_eq!(evaluate(&parse("ch3 - ch1").unwrap(), &input).unwrap().data, [1.0]);
        assert_eq!(evaluate(&parse("ch4").unwrap(), &input).err().unwrap(), "CH4 is off");
    }

    #[test]
    fn a_formula_is_stored_with_its_scale_and_knows_its_channels() {
        let mut f = Formula::new("ch2 * 2");
        f.per_div = 0.5;
        let text = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<Formula>(&text).unwrap(), f);
        assert_eq!(f.sources(), [false, true, false, false]);
        assert_eq!(Formula::new("ch1 xor ch3").sources(), [true, false, true, false]);
        assert_eq!(Formula::new("nonsense").sources(), [false; 4]);
        assert_eq!(Formula::new(&"1".repeat(200)).text().len(), BYTES);
    }
}
