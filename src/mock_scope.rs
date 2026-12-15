//! `--mock-scpi-scope`: the mock SCPI scope (`ownoscope_instruments::mock_scpi::server`)
//! served over a raw socket and VXI-11, for development and for trying connections over
//! a real network. Only in builds with the `mock` feature; never in release packages.

use std::io::BufRead;
use std::sync::Arc;
use std::time::Duration;

use ownoscope_instruments::clock::System;
use ownoscope_instruments::mock_scpi::server::{MockScpiScope, Options};
use ownoscope_instruments::sds1104xe::fake::{FakeScope, Trouble};
use ownoscope_instruments::transport::{SCPI_PORT, VXI11_PORTMAP};

pub fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--sds1104xe") {
        return sds1104xe(args);
    }
    let mut options = Options { tcp: SCPI_PORT, portmap: VXI11_PORTMAP, ..Options::default() };
    let mut rest = args.iter();
    let number = |what: &str, v: Option<&String>| -> Result<f64, String> {
        v.and_then(|v| v.parse().ok()).ok_or_else(|| format!("{what} needs a number"))
    };
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--mock-scpi-scope" => {}
            "--port" => options.tcp = number("--port", rest.next())? as u16,
            "--portmap" => options.portmap = number("--portmap", rest.next())? as u16,
            "--delay" => options.delay = Duration::from_secs_f64(number("--delay", rest.next())? / 1000.0),
            "--rate" => options.rate = Some(number("--rate", rest.next())?),
            "--allow-network" => options.ip = "0.0.0.0".into(),
            other => return Err(format!("--mock-scpi-scope does not take {other:?}")),
        }
    }
    let mock = match MockScpiScope::start(options.clone()) {
        // 111 needs root: any free port then.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && options.portmap == VXI11_PORTMAP => {
            eprintln!("the port mapper cannot have port 111 without root ({e}); it takes a free port");
            MockScpiScope::start(Options { portmap: 0, ..options.clone() })
        }
        other => other,
    }
    .map_err(|e| format!("could not listen: {e}"))?;
    let host = if options.ip == "0.0.0.0" { "<this computer>" } else { options.ip.as_str() };
    let portmap = match mock.vxi11.portmap {
        VXI11_PORTMAP => String::new(),
        port => format!("{port}:"),
    };
    println!("mock SCPI scope, for development only");
    println!("  raw socket: scpi:tcp:{host}:{}", mock.tcp);
    println!("  VXI-11:     scpi:vxi11:{host}:{portmap}inst0");
    if !options.delay.is_zero() || options.rate.is_some() {
        let rate = options.rate.map(|r| format!(", answers at {r} bytes/s")).unwrap_or_default();
        println!("  slow: {} ms before each answer{rate}", options.delay.as_millis());
    }
    println!("Lines typed here are carried out as on its front panel; Ctrl-C ends it.");
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if let Some(answer) = mock.panel(&line) {
            println!("{answer}");
        }
    }
    // Without a terminal, it serves on.
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// The fake SDS1104X-E, which answers as the recorded one did, instead of the mock.
fn sds1104xe(args: &[String]) -> Result<(), String> {
    let (mut host, mut port, mut model) = ("127.0.0.1", SCPI_PORT, "SDS1104X-E".to_string());
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--mock-scpi-scope" | "--sds1104xe" => {}
            "--port" => port = rest.next().and_then(|v| v.parse().ok()).ok_or("--port needs a number")?,
            "--allow-network" => host = "0.0.0.0",
            "--model" => model = rest.next().ok_or("--model needs a name, such as SDS1202X-E")?.clone(),
            other => return Err(format!("--mock-scpi-scope --sds1104xe does not take {other:?}")),
        }
    }
    let fake = FakeScope::model(Arc::new(System), &model);
    let port = fake.serve(host, port).map_err(|e| format!("could not listen: {e}"))?;
    println!("fake {model}, for development only");
    println!("  raw socket: scpi:tcp:{}:{port}", if host == "0.0.0.0" { "<this computer>" } else { host });
    println!("Type \"hang\" to have it stop answering, \"on\" to switch it off and on; Ctrl-C ends it.");
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        match line.trim() {
            "hang" => fake.trouble(Trouble::Hang(1)),
            "on" => fake.power_cycle(),
            other => println!("not known: {other:?}"),
        }
    }
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}
