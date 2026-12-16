//! `--scpi-query <address> <command>…`: send SCPI commands to an instrument with the
//! program's own client and print the answers, then what the error queue holds. For
//! trying the client against an instrument or our own server (`--scpi`) from another
//! computer.

use std::time::Duration;

use ownoscope_instruments::client::{self, Client, block};
use ownoscope_instruments::clock;
use ownoscope_instruments::transport::{Address, SCPI_PORT};

/// How much of a block is shown.
const SHOWN: usize = 16;
/// How much of a long answer is shown.
const LONG: usize = 200;

pub fn run(address: &str, commands: &[String]) -> Result<(), String> {
    let address = Address::parse(address, SCPI_PORT)?;
    let open = client::to(address, clock::system());
    let mut scpi = Client::new(open, clock::system(), Duration::from_secs(2))?;
    println!("{}", scpi.describe());
    for command in commands {
        if !command.contains('?') {
            scpi.again_if_lost(|c| c.send(command))?;
            println!("{command}");
            continue;
        }
        let answer = scpi.again_if_lost(|c| c.ask_first(command))?;
        match block(&answer) {
            Some((_, bytes)) if answer.starts_with(b"#") => {
                let start: Vec<String> = bytes.iter().take(SHOWN).map(|b| format!("{b:02x}")).collect();
                let more = if bytes.len() > SHOWN { " …" } else { "" };
                println!("{command} → block of {} bytes: {}{more}", bytes.len(), start.join(" "));
            }
            _ => {
                let text = String::from_utf8_lossy(&answer);
                let text = text.trim();
                match text.char_indices().nth(LONG) {
                    Some((cut, _)) => println!("{command} → {} … ({} characters)", &text[..cut], text.len()),
                    None => println!("{command} → {text}"),
                }
            }
        }
    }
    for e in scpi.again_if_lost(Client::errors)? {
        println!("error: {e}");
    }
    Ok(())
}
