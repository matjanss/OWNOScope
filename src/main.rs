#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// First, so that its macros reach every module.
#[macro_use]
mod output;

mod app;
mod awake;
mod bench;
mod cal_source;
mod capture;
mod headless;
mod lang;
#[cfg(target_os = "macos")]
mod macos_menu;
mod mcp;
#[cfg(feature = "mock")]
mod mock_scope;
mod scpi;
mod scpi_log;
mod scpi_query;
mod server;
mod updates;

// The core (crate `ownoscope-core`), named at the root so that `crate::settings` and
// the like read as before.
#[cfg(test)]
use ownoscope_core::testutil;
use ownoscope_core::{
    acquisition, analysis, autorange, autoset, bode, calibration, charge, convert, correction, counter, declog, decode,
    demo, devices, edit, ess, ess_run, export, eye, firmware, formula, hunt, identify, impedance, jitter, levels,
    limits, logger, mask, measure, persistence, phosphor, picture, power, probecomp, report, search, selftest,
    settings, setup, signal_files, softtrig, sound, source_cal, spectrogram, spectrum, stimulus, stream, surface,
    sweep, timeline, timeline_search, tones, tracking, ts_params, vds1022, vendor,
};
// The test generator, from the instrument layer since run 53.
use ownoscope_instruments::generators::siggen as generator;

use std::path::PathBuf;

fn main() -> eframe::Result {
    // Calibration and firmware are kept where the window keeps its settings.
    ownoscope_core::data_folder::set(eframe::storage_dir("OWNOScope"));
    let mut args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        attach_console();
    }
    take_scpi_log(&mut args);
    if args.len() == 1 {
        finish_update_start();
    }
    match run_command(&args) {
        Some(0) => Ok(()),
        Some(code) => std::process::exit(code),
        None => run_window(&args),
    }
}

/// A new version that never gets to run for a while is taken back after a few starts: then
/// the old files are put back and the old program started.
fn finish_update_start() {
    let Some(folder) = ownoscope_core::data_folder::get().map(|f| f.join("updates")) else { return };
    if updates::apply::on_start(&folder, env!("CARGO_PKG_VERSION")) == updates::apply::Started::RolledBack {
        if let Ok(exe) = std::env::current_exe() {
            updates::apply::relaunch(&exe);
        }
        std::process::exit(0);
    }
}

/// Goes with whatever else is asked for, so it is taken out first.
fn take_scpi_log(args: &mut Vec<String>) {
    let Some(at) = args.iter().position(|a| a == "--scpi-log") else { return };
    let started = match args.get(at + 1) {
        Some(file) if !file.starts_with("--") => scpi_log::start(std::path::Path::new(file)),
        _ => Err("--scpi-log needs a file".into()),
    };
    if let Err(e) = started {
        eprintln!("FAILED: {e}");
        std::process::exit(2);
    }
    args.drain(at..at + 2);
}

/// Whether the command line has this option.
fn has(args: &[String], option: &str) -> bool {
    args.iter().any(|a| a == option)
}

/// The option's place in the command line.
fn at(args: &[String], options: &[&str]) -> Option<usize> {
    args.iter().position(|a| options.contains(&a.as_str()))
}

/// The word after the option at `at`, unless that is another option.
fn value(args: &[String], at: usize) -> Option<&str> {
    args.get(at + 1).filter(|v| !v.starts_with("--")).map(String::as_str)
}

/// The exit code of a command that failed with `label` before the message, or 0.
fn finish(result: Result<(), String>, label: &str) -> i32 {
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{label}: {e}");
            1
        }
    }
}

/// A command that runs without the window: its exit code, or `None` when the command line
/// asks for the window. The order matters (`--capture` before `--autoset`, which can be
/// asked for with it).
fn run_command(args: &[String]) -> Option<i32> {
    let rest = &args[1..];
    if has(args, "--version") || has(args, "-V") {
        println!("ownoscope {}", env!("CARGO_PKG_VERSION"));
        return Some(0);
    }
    if has(args, "--list-devices") {
        list_devices();
        if has(args, "--network") {
            list_network();
        }
        return Some(0);
    }
    if has(args, "--update-check") {
        return Some(match updates::describe(has(args, "--prereleases")) {
            Ok(text) => {
                print!("{text}");
                0
            }
            Err(e) => {
                eprintln!("could not check: {e}");
                1
            }
        });
    }
    if let Some(at) = at(args, &["--probe"]) {
        let ok = probe(value(args, at), has(args, "--download-firmware"));
        return Some(if ok { 0 } else { 1 });
    }
    if has(args, "--mcp") {
        return Some(finish(mcp_command(rest), "FAILED"));
    }
    if has(args, "--mock-scpi-scope") {
        #[cfg(feature = "mock")]
        let done = mock_scope::run(rest);
        #[cfg(not(feature = "mock"))]
        let done: Result<(), String> =
            Err("this build has no mock scope; build it with `cargo build --features mock`".into());
        return Some(finish(done, "FAILED"));
    }
    if has(args, "--scpi") {
        return Some(finish(scpi_command(rest), "FAILED"));
    }
    if has(args, "--log-decoded") {
        attach_console();
        return Some(finish(log_decoded_command(rest), "logging failed"));
    }
    if has(args, "--record") {
        attach_console();
        return Some(finish(record_command(rest), "recording failed"));
    }
    if has(args, "--capture") {
        return Some(finish(capture_command(rest), "FAILED"));
    }
    if has(args, "--autoset") {
        return Some(finish(headless::autoset(has(args, "--demo")), "FAILED"));
    }
    let gain = at(args, &["--calibrate-gain"]);
    if has(args, "--calibrate") || gain.is_some() {
        let wanted = match gain {
            Some(at) => match gain_request(args.get(at + 1), args.get(at + 2)) {
                Some(w) => w,
                None => {
                    eprintln!("usage: --calibrate-gain <1|2> <volts on that input>");
                    return Some(2);
                }
            },
            None if has(args, "--factory") => acquisition::CalState::Reset,
            None => acquisition::CalState::Start,
        };
        return Some(finish(headless::calibrate(wanted), "FAILED"));
    }
    if has(args, "--selftest") {
        return Some(match headless::selftest(has(args, "--demo")) {
            Ok(true) => 0,
            Ok(false) => 1,
            Err(e) => finish(Err(e), "FAILED"),
        });
    }
    if has(args, "--trigger-check") {
        return Some(finish(headless::trigger_check(), "FAILED"));
    }
    if let Some(at) = at(args, &["--scpi-query"]) {
        let words: Vec<String> = args[at + 1..].iter().take_while(|a| !a.starts_with("--")).cloned().collect();
        let result = match words.split_first() {
            Some((address, commands)) if !commands.is_empty() => scpi_query::run(address, commands),
            _ => Err("--scpi-query needs an address and a command, such as 192.168.1.5 \"*IDN?\"".into()),
        };
        return Some(finish(result, "FAILED"));
    }
    if let Some(at) = at(args, &["--calibrate-source"]) {
        let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).map_or("", String::as_str);
        let result = match value(args, at).and_then(cal_source::kind_named) {
            Some(kind) => cal_source::run(kind, port, has(args, "--both")),
            None => Err("--calibrate-source needs test, siglent, jds6600 or sound".into()),
        };
        return Some(finish(result, "FAILED"));
    }
    if let Some(at) = at(args, &["--pattern"]) {
        // For the manual's pictures (`tools/docshots.py`): the generator commands that play
        // one of the bench's lines. They rest low, so the lines are sent upside down.
        let result = match value(args, at).and_then(bench::patterns::commands) {
            Some(commands) => {
                println!("{}", commands.join("; "));
                Ok(())
            }
            None => Err(format!("--pattern needs one of: {}", bench::patterns::NAMES.join(", "))),
        };
        return Some(finish(result, "FAILED"));
    }
    if let Some(at) = at(args, &["--bench", "--siggen"]) {
        let value = value(args, at);
        let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).map(String::as_str);
        let result = match (args[at].as_str(), value) {
            ("--bench", only) => bench::run(port, only),
            (_, Some(commands)) => bench::send(port, commands),
            (_, None) => Err("--siggen needs a command, such as \"square 1 1000\"".into()),
        };
        return Some(finish(result, "FAILED"));
    }
    None
}

/// What the command line gives the window.
#[derive(Default)]
struct WindowOptions {
    screenshot: Option<PathBuf>,
    setup: Option<app::Saved>,
    open: Option<PathBuf>,
}

/// The options of the window itself; `Ok(None)` when `--help` was asked for and printed.
fn window_options(args: &[String]) -> Result<Option<WindowOptions>, i32> {
    let mut options = WindowOptions::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                i += 1;
                options.screenshot = args.get(i).map(PathBuf::from);
                if options.screenshot.is_none() {
                    eprintln!("--screenshot needs a file name");
                    return Err(2);
                }
            }
            "--setup" => {
                i += 1;
                let Some(path) = args.get(i) else {
                    eprintln!("--setup needs a file name");
                    return Err(2);
                };
                match app::Saved::read(path.as_ref()) {
                    Ok(s) => options.setup = Some(s),
                    Err(e) => {
                        eprintln!("could not load {path}: {e}");
                        return Err(2);
                    }
                }
            }
            "--open" => {
                i += 1;
                let Some(path) = args.get(i) else {
                    eprintln!("--open needs a file name");
                    return Err(2);
                };
                options.open = Some(PathBuf::from(path));
            }
            "--help" | "-h" => {
                print_help();
                return Ok(None);
            }
            // Older macOS gives this to programs started from the Finder.
            a if a.starts_with("-psn_") => {}
            other => {
                eprintln!("unknown argument {other:?}; --help lists the options");
                return Err(2);
            }
        }
        i += 1;
    }
    Ok(Some(options))
}

fn print_help() {
    println!(
        "OWNO Scope — live viewer for the OWON VDS1022 / VDS1022i

  --setup <file.json>       start with a setup saved from the window
  --open <capture.csv>      start by showing a saved capture
  --screenshot <file.png>   draw ~120 frames, save the window as PNG and exit
  --list-devices            the scopes and USBTMC instruments found, with their
                            connection strings; with --network also SCPI
                            instruments on the LAN
  --probe [connection]      open a scope (the first found, or the one named, or
                            \"demo\") without the window and take one capture
  --download-firmware       with --probe: fetch the firmware the scope needs if missing
  --autoset [--demo]        run auto set without the window and print the result
  --record <file> --seconds <n>
                            every sample to a CSV or WAV file, without gaps; 5 ms/div
                            (100 kS/s) or slower; takes --setup <file.json>, --demo
  --log-decoded <file>      follow a serial line and write its messages to a file,
                            for --seconds <n> or until interrupted; takes --channel
                            1 to 4, --baud, --data-bits, --parity none|even|odd,
                            --stop-bits, --inverted, --read-as nmea|bytes|at|midi|
                            modbus-rtu|modbus-ascii, --format csv|text|raw|json,
                            --setup <file.json> (5 ms/div or slower), --demo
  --capture <file.csv>      capture without the window, print the readings; takes
                            --setup <file.json>, --source <address>, --autoset, --count <n>, --json,
                            --timeout <seconds> and --demo
  --scpi [port]             remote control (SCPI over TCP, port 5025) without the
                            window; takes --demo, and --allow-network to let other
                            computers connect
  --mcp                     tools for an AI agent (Model Context Protocol on standard
                            input and output); takes --demo, or --connect host:port
                            to drive a program that listens for remote control
  --selftest [--demo]       with nothing on the inputs, or both held at 0 V: read
                            the zero line and noise of every range
  --trigger-check           with a signal on CH1: test the trigger at every timebase
  --calibrate               with nothing on the inputs: calibrate the zero line
  --factory                 with --calibrate: go back to the factory calibration
  --calibrate-gain <ch> <V> with a known steady voltage on channel 1 or 2: set the
                            amplification of the ranges it fits
  --update-check [--prereleases]
                            ask GitHub for the newest release and say what the
                            notice's Update button would do here; changes nothing
  --scpi-query <address> <command>…
                            send SCPI commands to an instrument (host, host:port,
                            scpi:vxi11:host, scpi:hislip:host, a VISA name such
                            as TCPIP0::host::inst0::INSTR or
                            USB0::0x1AB1::0x04CE::serial::INSTR,
                            scpi:usbtmc:1ab1:04ce, a serial port such as
                            /dev/ttyUSB0:9600, /dev/usbtmc0) and print the
                            answers and its errors
  --bench [name]            with the signal generator on CH1 and CH2: run the bench tests
  --siggen <commands>       send commands to the signal generator, separated by ;
  --port <serial port>      the signal generator, for --bench and --siggen
  --scpi-log <file>         with any of the above: write what is said to network
                            instruments to a file, to report a scope that does
                            not work
  --version, -V             print the version
  --help, -h                print this list"
    );
}

/// The window (or, with `--screenshot`, its picture).
fn run_window(args: &[String]) -> eframe::Result {
    let WindowOptions { screenshot, setup, open } = match window_options(args) {
        Ok(Some(options)) => options,
        Ok(None) => return Ok(()),
        Err(code) => std::process::exit(code),
    };

    // Read it now, so that errors show before the window opens.
    let open = open.map(|path| {
        let fallback = settings::Settings::default();
        match app::read_series(&path, fallback) {
            Ok(_) => path,
            Err(e) => {
                eprintln!("could not open {}: {e}", path.display());
                std::process::exit(2);
            }
        }
    });

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("OWNO Scope")
        .with_icon(app::icon())
        .with_inner_size([1360.0, 820.0])
        .with_min_inner_size([900.0, 560.0]);
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    if screenshot.is_some() {
        options.persist_window = false;
        // Keep drawing in the background so the picture always arrives.
        options.run_and_return = true;
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
    }

    if screenshot.is_some() {
        // A blanked or locked screen delivers no frames: give up instead of hanging.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(60));
            eprintln!("no screenshot after 60 s; is the screen blanked or locked?");
            std::process::exit(1);
        });
    }

    eframe::run_native(
        // Not shown: it names the folder the settings are kept in.
        "OWNOScope",
        options,
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            macos_menu::add_window_menu();
            Ok(Box::new(app::Shell::new(app::OscApp::new(cc, screenshot, setup, open))))
        }),
    )
}

/// `--mcp`: tools for an AI agent on standard input and output.
fn mcp_command(args: &[String]) -> Result<(), String> {
    let (mut demo, mut connect) = (false, None);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--mcp" => {}
            "--demo" => demo = true,
            "--connect" => connect = Some(rest.next().ok_or("--connect needs host:port")?),
            other => return Err(format!("--mcp does not take {other:?}")),
        }
    }
    let link = match connect {
        Some(address) => mcp::Link::there(address)?,
        None => mcp::Link::here(demo),
    };
    mcp::serve(link, std::io::stdin().lock(), std::io::stdout().lock())
}

/// `--scpi`: remote control without the window, until the program is ended.
fn scpi_command(args: &[String]) -> Result<(), String> {
    let mut port = server::PORT;
    let (mut network, mut demo) = (false, false);
    let mut rest = args.iter().peekable();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--scpi" => {
                if let Some(value) = rest.next_if(|v| !v.starts_with("--")) {
                    port = value.parse().map_err(|_| format!("{value:?} is no port number"))?;
                }
            }
            "--allow-network" => network = true,
            "--demo" => demo = true,
            other => return Err(format!("--scpi does not take {other:?}")),
        }
    }
    headless::serve(port, network, demo)
}

/// `--capture`: captures without the window.
fn capture_command(args: &[String]) -> Result<(), String> {
    let o = capture::Options::parse(args)?;
    let saved = match &o.setup {
        Some(path) => app::Saved::read(path).map_err(|e| format!("could not load {}: {e}", path.display()))?,
        None => app::Saved::default(),
    };
    let (settings, metrics, delay, corrections) = saved.for_capture();
    let out = capture::run(&o, settings, metrics, delay, corrections)?;
    // A reader that stops early, such as `head`, is no fault.
    let _ = std::io::Write::write_all(&mut std::io::stdout(), format!("{}\n", out.trim_end()).as_bytes());
    Ok(())
}

/// `--record`: every sample to a file, without the window. Without a setup it takes
/// both channels at their defaults and 5 ms/div, 100 kS/s.
fn record_command(args: &[String]) -> Result<(), String> {
    let o = capture::Record::parse(args)?;
    let saved = match &o.setup {
        Some(path) => app::Saved::read(path).map_err(|e| format!("could not load {}: {e}", path.display()))?,
        None => app::Saved::default(),
    };
    let mut settings = saved.for_capture().0;
    if o.setup.is_none() {
        settings.time_per_div = 5e-3;
    }
    let out = capture::record(&o, settings)?;
    let _ = std::io::Write::write_all(&mut std::io::stdout(), format!("{out}\n").as_bytes());
    Ok(())
}

/// `--log-decoded`: the messages of a serial line to a file, without the window. Without
/// a setup it takes the defaults and 5 ms/div (100 kS/s).
fn log_decoded_command(args: &[String]) -> Result<(), String> {
    let o = capture::LogDecoded::parse(args)?;
    let saved = match &o.setup {
        Some(path) => app::Saved::read(path).map_err(|e| format!("could not load {}: {e}", path.display()))?,
        None => app::Saved::default(),
    };
    let mut settings = saved.for_capture().0;
    if o.setup.is_none() {
        settings.time_per_div = 5e-3;
    }
    let out = capture::log_decoded(&o, settings)?;
    let _ = std::io::Write::write_all(&mut std::io::stdout(), format!("{out}\n").as_bytes());
    Ok(())
}

/// Release builds on Windows have no console of their own: borrow the one the
/// program was started from, so that command-line output is visible.
fn attach_console() {
    #[cfg(target_os = "windows")]
    // SAFETY: the call has no preconditions; it fails harmlessly without a parent console.
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// The channel and voltage after `--calibrate-gain`.
fn gain_request(channel: Option<&String>, volts: Option<&String>) -> Option<acquisition::CalState> {
    let channel: usize = channel?.parse().ok().filter(|c| (1..=2).contains(c))?;
    let volts: f64 = volts?.parse().ok().filter(|v: &f64| v.is_finite())?;
    Some(acquisition::CalState::Gain(channel - 1, volts))
}

/// Print the scopes found and their connection strings.
fn list_devices() {
    let all = devices::scopes();
    if all.is_empty() {
        println!("no scope found");
    }
    for c in &all {
        let which = if c.unique { "" } else { " (any of them; add :<serial> for one)" };
        println!("{}  {}{which}", c.connection, c.label);
    }
    println!("demo  the demo signal");
    println!("sound  the sound input");
    for f in ownoscope_instruments::usb::tmc::list() {
        let kind = if f.usb488 { "USB488" } else { "USBTMC" };
        let name = f.name.as_deref().unwrap_or("instrument");
        let which = if f.target.serial.is_some() { "" } else { " (serial number not read; any with these ids)" };
        println!("{}  {name} ({kind}){which}", f.target.connection());
    }
}

/// Search the LAN for instruments and print their connection strings.
fn list_network() {
    use ownoscope_instruments::lan;
    println!("searching the LAN for {} s (mDNS, VXI-11 broadcast) …", lan::SEARCH.as_secs());
    let found = lan::search(&lan::Options::lan(lan::SEARCH));
    if found.is_empty() {
        println!("no instrument found on the LAN");
    }
    for f in &found {
        let who = match (&f.identity, &f.name) {
            (Some(id), _) => [id.maker.as_str(), id.model.as_str(), id.serial.as_str()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" "),
            (None, Some(name)) => name.clone(),
            (None, None) => "unknown instrument".into(),
        };
        println!("{}  {who} ({})", f.address.connection(), f.how.label());
    }
}

/// Open a scope through its driver without the window, as the window would, and take
/// one capture. False when that failed.
fn probe(want: Option<&str>, download: bool) -> bool {
    use ownoscope_instruments::registry::{self, Fit};
    use std::sync::{Arc, Mutex};
    let clock: Arc<dyn ownoscope_instruments::clock::Clock> = Arc::new(ownoscope_instruments::clock::System);
    if want == Some("demo") {
        let scene = Arc::new(Mutex::new(demo::Scene::default()));
        return take_one(Box::new(demo::scope::DemoScope::new(scene, clock)));
    }
    let (found, trouble) = devices::search(want, clock.clone());
    if let Some(why) = trouble {
        println!("FAILED: {why}");
        return false;
    }
    let all = devices::registry().candidates(&found);
    let fitting: Vec<_> = all
        .into_iter()
        .map(|c| {
            let fit = want.map_or(Fit::Yes, |w| registry::fit(w, &c));
            (c, fit)
        })
        .filter(|(_, fit)| *fit != Fit::No)
        .collect();
    if fitting.is_empty() {
        println!("no scope found{}", want.map(|w| format!(" for {w}")).unwrap_or_default());
        return false;
    }
    for (candidate, fit) in fitting {
        println!("found: {} ({})", candidate.label, candidate.connection);
        let open = || devices::open(candidate.clone(), devices::env(|l| println!("{l}"), clock.clone()), None);
        let mut got = open();
        if let Ok(devices::Got::NeedFirmware(request)) = &got {
            if !download {
                println!(
                    "{} needs {}, not downloaded yet; add --download-firmware to fetch it from {}",
                    candidate.label, request.name, request.url
                );
                return false;
            }
            match firmware::download(request) {
                Ok(path) => println!("firmware saved to {}", path.display()),
                Err(e) => {
                    println!("FAILED: {e}");
                    return false;
                }
            }
            got = open();
        }
        match got {
            Ok(devices::Got::Ready(scope)) => {
                let id = scope.identity();
                if let Fit::Serial(serial) = &fit
                    && id.serial != *serial
                {
                    println!("{} is not the scope asked for", registry::named(&candidate, &id.serial));
                    continue;
                }
                println!("connection: {}", registry::named(&candidate, &id.serial));
                return take_one(scope);
            }
            Ok(devices::Got::NeedFirmware(request)) => println!("FAILED: {} is still missing", request.name),
            Ok(devices::Got::Reconnect(back, _)) => {
                println!("the scope restarts as {:04x}:{:04x}; probe again", back.vendor, back.product)
            }
            Err(e) => println!("FAILED: {e}"),
        }
        return false;
    }
    false
}

/// Set an open scope up as the window starts and print one capture.
fn take_one(mut scope: Box<dyn ownoscope_instruments::scope::Scope>) -> bool {
    use ownoscope_instruments::scope::{Acquisition, Event};
    let id = scope.identity().clone();
    let parts = [("serial ", &id.serial), ("board ", &id.hardware), ("firmware ", &id.firmware)];
    let known = parts.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!(" · {k}{v}"));
    println!("OK: {} {}{}", id.maker, id.model, known.collect::<String>());
    let st = settings::Settings::default().for_scope(scope.as_ref());
    let started = scope.apply(&setup::setup(&st)).and_then(|_| scope.start(Acquisition::Triggered));
    if let Err(e) = started {
        println!("setting up failed: {e}");
        return false;
    }
    for _ in 0..40 {
        match scope.poll(std::time::Duration::from_millis(60)) {
            Ok(Event::Capture(c)) => {
                println!(
                    "capture at {}S/s, trigger at sample {:.0}",
                    settings::fmt_si(c.sample_rate, ""),
                    c.trigger_at
                );
                for (n, samples) in c.channels.iter().enumerate() {
                    let Some(samples) = samples else { continue };
                    let (lo, hi) = samples.raw.iter().fold((i16::MAX, i16::MIN), |(a, b), &x| (a.min(x), b.max(x)));
                    let count = c.frequency.get(n).copied().flatten();
                    println!(
                        "CH{}: {} samples, {} to {} ({} to {}){}",
                        n + 1,
                        samples.len(),
                        lo,
                        hi,
                        settings::fmt_si(lo as f64 * samples.volts_per_step + samples.volts_at_zero, "V"),
                        settings::fmt_si(hi as f64 * samples.volts_per_step + samples.volts_at_zero, "V"),
                        count.map(|f| format!(", counter {}", settings::fmt_si(f, "Hz"))).unwrap_or_default()
                    );
                }
                let _ = scope.stop();
                return true;
            }
            Ok(_) => {}
            Err(e) => {
                println!("capture failed: {e}");
                return false;
            }
        }
    }
    println!("no capture within the time");
    false
}
