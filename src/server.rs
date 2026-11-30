//! The TCP port for remote control: one line of commands at a time per connection.
//! It listens on this computer only, unless other computers are let in. There is no
//! password: whoever can connect can set the scope and read its captures.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use crate::acquisition::Shared;
use crate::scpi::{Instrument, mind_single};

/// The port SCPI instruments usually listen on.
pub const PORT: u16 = 5025;
/// Longest line of commands.
const LINE: u64 = 4096;
const MOST_CLIENTS: usize = 8;

/// A listening port; closed, with its connections, when dropped.
pub struct Server {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    pub address: SocketAddr,
}

impl Server {
    /// Listen on `port` (0 picks a free one), for other computers too if `network`.
    pub fn start(shared: Arc<Shared>, ctx: egui::Context, port: u16, network: bool) -> Result<Server, String> {
        let host = if network { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        let listener = TcpListener::bind((host, port)).map_err(|e| format!("port {port}: {e}"))?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let clients = Arc::new(AtomicUsize::new(0));
        let accept = move || {
            while !stopped.load(Ordering::Relaxed) {
                mind_single(&shared, &ctx);
                let Ok((stream, from)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(20));
                    continue;
                };
                if clients.load(Ordering::Relaxed) >= MOST_CLIENTS {
                    continue;
                }
                shared.log(format!("remote control: {from} connected"));
                clients.fetch_add(1, Ordering::Relaxed);
                let instrument = Instrument::new(shared.clone(), ctx.clone());
                let (stopped, clients) = (stopped.clone(), clients.clone());
                thread::spawn(move || {
                    serve(stream, instrument, &stopped);
                    clients.fetch_sub(1, Ordering::Relaxed);
                });
            }
        };
        let thread = thread::Builder::new().name("remote".into()).spawn(accept).map_err(|e| e.to_string())?;
        Ok(Server { stop, thread: Some(thread), address })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A web page open in a browser can send requests to a port on this computer. Their
/// first line gives them away, before anything in them is taken as a command.
fn from_a_browser(line: &str) -> bool {
    let method = ["GET ", "POST ", "PUT ", "HEAD ", "OPTIONS ", "DELETE ", "PATCH ", "CONNECT "];
    method.iter().any(|m| line.starts_with(m)) || line.contains(" HTTP/")
}

fn serve(stream: TcpStream, mut instrument: Instrument, stop: &AtomicBool) {
    // Some systems hand on the listener's mode.
    if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(Duration::from_millis(200))).is_err() {
        return;
    }
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_nodelay(true);
    let Ok(mut out) = stream.try_clone() else { return };
    let mut input = BufReader::new(stream);
    let mut line = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let room = (LINE + 1).saturating_sub(line.len() as u64);
        match input.by_ref().take(room).read_until(b'\n', &mut line) {
            Ok(0) => return,
            Ok(_) => {}
            // What has arrived stays in `line` until the rest comes.
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(_) => return,
        }
        if line.len() as u64 > LINE {
            return;
        }
        if line.last() != Some(&b'\n') {
            continue;
        }
        let text = String::from_utf8_lossy(&line).trim().to_string();
        line.clear();
        if from_a_browser(&text) {
            return;
        }
        for reply in instrument.line(&text) {
            if out.write_all(&reply.bytes()).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Session;
    use crate::settings::{Settings, SourcePref};

    fn start() -> (Session, Server, TcpStream) {
        let session = Session::start(Settings { source: SourcePref::Demo, ..Settings::default() });
        let server = Server::start(session.shared.clone(), egui::Context::default(), 0, false).unwrap();
        assert!(server.address.ip().is_loopback());
        let client = TcpStream::connect(server.address).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        (session, server, client)
    }

    #[test]
    fn commands_come_and_answers_go_over_tcp() {
        let (_session, server, mut client) = start();
        let mut lines = BufReader::new(client.try_clone().unwrap()).lines();
        // A line in two pieces, and two queries on one line.
        client.write_all(b":TIM:SCAL 1ms\r\n:TIM:SC").unwrap();
        thread::sleep(Duration::from_millis(300));
        client.write_all(b"AL?;*OPC?\n").unwrap();
        assert_eq!(lines.next().unwrap().unwrap(), "1e-3");
        assert_eq!(lines.next().unwrap().unwrap(), "1");
        drop(server);
        // The connection ends with the server.
        assert!(lines.next().is_none_or(|l| l.is_err()));
    }

    #[test]
    fn a_web_request_and_an_endless_line_are_cut_off() {
        for sent in [b"POST / HTTP/1.1\r\n\r\n:STOP\n".to_vec(), vec![b'A'; 2 * LINE as usize]] {
            let (session, _server, mut client) = start();
            client.write_all(&sent).unwrap();
            let mut rest = Vec::new();
            // Closed, without an answer.
            let _ = client.read_to_end(&mut rest);
            assert!(rest.is_empty());
            assert!(session.shared.settings.lock().unwrap().running);
        }
    }
}
