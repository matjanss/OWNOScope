//! A small VXI-11 instrument on this computer, for tests (and the mock scope later):
//! a port mapper over TCP and UDP on ports of its own (not 111) and a core channel
//! whose one device, `inst0`, answers each message with what `answer` gives.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::rpc::{self, Reader, Xdr};
use super::*;

pub type Answer = Box<dyn FnMut(&[u8]) -> Option<Vec<u8>> + Send>;

struct Device {
    answer: Answer,
    /// The message being written.
    incoming: Vec<u8>,
    /// The answer not yet read.
    outgoing: VecDeque<u8>,
    /// What a read that timed out is answered with after all, to whoever reads next: as
    /// a Rigol DS1000Z does it, the link itself then dead.
    late: Option<Vec<u8>>,
    arrived_late: Option<Vec<u8>>,
    dead: Vec<i32>,
}

#[derive(Default)]
struct Counts {
    writes: AtomicUsize,
    clears: AtomicUsize,
    opened: AtomicUsize,
    closed: AtomicUsize,
}

pub struct Server {
    /// The port mapper's TCP port.
    pub portmap: u16,
    /// The port mapper's UDP port.
    pub portmap_udp: u16,
    /// The core channel's port.
    pub core: u16,
    counts: Arc<Counts>,
    connections: Arc<Mutex<Vec<TcpStream>>>,
    device: Arc<Mutex<Device>>,
}

impl Server {
    /// Have the next read that times out kill its link, and `answer` come for it late.
    pub fn answer_late(&self, answer: &[u8]) {
        self.device.lock().unwrap().late = Some(answer.to_vec());
    }

    /// Start it on this computer only, the port mapper on a port of its own; `most` is
    /// the most bytes a write or read carries.
    pub fn start(answer: impl FnMut(&[u8]) -> Option<Vec<u8>> + Send + 'static, most: u32) -> Server {
        Server::start_at("127.0.0.1", 0, answer, most).unwrap()
    }

    /// Start it on `ip` (`0.0.0.0` for the LAN), the port mapper on `portmap` over TCP
    /// and UDP (111 as on an instrument, which needs root; 0 for any free ports).
    pub fn start_at(
        ip: &str,
        portmap: u16,
        answer: impl FnMut(&[u8]) -> Option<Vec<u8>> + Send + 'static,
        most: u32,
    ) -> std::io::Result<Server> {
        let device = Arc::new(Mutex::new(Device {
            answer: Box::new(answer),
            incoming: Vec::new(),
            outgoing: VecDeque::new(),
            late: None,
            arrived_late: None,
            dead: Vec::new(),
        }));
        let counts = Arc::new(Counts::default());
        let connections = Arc::new(Mutex::new(Vec::new()));
        let core_listener = TcpListener::bind((ip, 0))?;
        let core = core_listener.local_addr()?.port();
        let portmap_listener = TcpListener::bind((ip, portmap))?;
        // The same port as over TCP where one was asked for.
        let udp = UdpSocket::bind((ip, portmap))?;
        let portmap = portmap_listener.local_addr()?.port();
        let portmap_udp = udp.local_addr()?.port();

        std::thread::spawn(move || {
            for stream in portmap_listener.incoming().flatten() {
                std::thread::spawn(move || serve(stream, |call| portmapper(call, core)));
            }
        });
        std::thread::spawn(move || {
            let mut buffer = [0u8; 1500];
            while let Ok((n, from)) = udp.recv_from(&mut buffer) {
                if let Ok(call) = rpc::read_call(&buffer[..n]) {
                    let _ = udp.send_to(&portmapper(call, core), from);
                }
            }
        });
        let (c, open, kept) = (counts.clone(), connections.clone(), device.clone());
        std::thread::spawn(move || {
            for stream in core_listener.incoming().flatten() {
                open.lock().unwrap().push(stream.try_clone().unwrap());
                let (device, counts) = (device.clone(), c.clone());
                std::thread::spawn(move || serve(stream, |call| core_channel(call, &device, &counts, most)));
            }
        });
        Ok(Server { portmap, portmap_udp, core, counts, connections, device: kept })
    }

    /// Close every connection to the core channel, as a network that drops would.
    pub fn cut(&self) {
        for stream in self.connections.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn writes(&self) -> usize {
        self.counts.writes.load(Ordering::SeqCst)
    }

    pub fn clears(&self) -> usize {
        self.counts.clears.load(Ordering::SeqCst)
    }

    pub fn links_opened(&self) -> usize {
        self.counts.opened.load(Ordering::SeqCst)
    }

    /// Links closed by the client (after it returns, a moment may pass).
    pub fn links_closed(&self) -> usize {
        let start = Instant::now();
        while self.counts.closed.load(Ordering::SeqCst) == 0 && start.elapsed() < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.counts.closed.load(Ordering::SeqCst)
    }
}

/// Answer the RPC calls arriving on one connection.
fn serve(mut stream: TcpStream, mut handle: impl FnMut(rpc::Call) -> Vec<u8>) {
    let mut arrived = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => arrived.extend_from_slice(&chunk[..n]),
        }
        while let Ok(Some(message)) = rpc::take_record(&mut arrived) {
            let Ok(call) = rpc::read_call(&message) else { return };
            let reply = handle(call);
            // Nothing to say: the call stays unanswered.
            if !reply.is_empty() && stream.write_all(&rpc::record(&reply)).is_err() {
                return;
            }
        }
    }
}

fn portmapper(mut call: rpc::Call, core: u16) -> Vec<u8> {
    if call.program != rpc::PORTMAP_PROGRAM || call.procedure != rpc::GETPORT {
        return rpc::reply(call.xid, rpc::PROCEDURE_UNAVAILABLE, &[]);
    }
    let wanted = (call.args.u32(), call.args.u32(), call.args.u32());
    let port = if wanted == (Ok(CORE), Ok(VERSION), Ok(rpc::TCP)) { core as u32 } else { 0 };
    rpc::reply(call.xid, 0, &Xdr::new().u32(port).0)
}

fn core_channel(call: rpc::Call, device: &Mutex<Device>, counts: &Counts, most: u32) -> Vec<u8> {
    let xid = call.xid;
    if call.program != CORE {
        return rpc::reply(xid, rpc::PROGRAM_UNAVAILABLE, &[]);
    }
    match core_call(call, device, counts, most) {
        Ok(results) if results.is_empty() => Vec::new(),
        Ok(results) => rpc::reply(xid, 0, &results),
        Err(_) => rpc::reply(xid, 4, &[]),
    }
}

/// The results; nothing at all for a call over a dead link.
fn core_call(mut call: rpc::Call, device: &Mutex<Device>, counts: &Counts, most: u32) -> Result<Vec<u8>, Fault> {
    if call.procedure != CREATE_LINK {
        let link = Reader::new(call.args.rest()).i32()?;
        if device.lock().unwrap().dead.contains(&link) {
            return Ok(Vec::new());
        }
    }
    let a: &mut Reader = &mut call.args;
    Ok(match call.procedure {
        CREATE_LINK => {
            let (_client, _lock, _lock_timeout) = (a.i32()?, a.bool()?, a.u32()?);
            if a.opaque()? != DEVICE.as_bytes() {
                return Ok(Xdr::new().i32(21).i32(0).u32(0).u32(0).0);
            }
            let link = counts.opened.fetch_add(1, Ordering::SeqCst) as i32 + 1;
            Xdr::new().i32(0).i32(link).u32(0).u32(most).0
        }
        DEVICE_WRITE => {
            let (_link, _io, _lock, flags, data) = (a.i32()?, a.u32()?, a.u32()?, a.u32()?, a.opaque()?);
            counts.writes.fetch_add(1, Ordering::SeqCst);
            if data.len() > most as usize {
                return Ok(Xdr::new().i32(5).u32(0).0);
            }
            let mut d = device.lock().unwrap();
            d.incoming.extend_from_slice(data);
            if flags & END != 0 {
                let message = std::mem::take(&mut d.incoming);
                if let Some(answer) = (d.answer)(&message) {
                    d.outgoing = answer.into();
                }
            }
            Xdr::new().i32(0).u32(data.len() as u32).0
        }
        DEVICE_READ => {
            let (link, size, io) = (a.i32()?, a.u32()?, a.u32()?);
            let start = Instant::now();
            loop {
                let mut d = device.lock().unwrap();
                if let Some(late) = d.arrived_late.take() {
                    break Xdr::new().i32(0).i32(REASON_END).opaque(&late).0;
                }
                if !d.outgoing.is_empty() {
                    let n = d.outgoing.len().min(size as usize).min(most as usize);
                    let data: Vec<u8> = d.outgoing.drain(..n).collect();
                    let reason = if d.outgoing.is_empty() { REASON_END } else { 0 };
                    break Xdr::new().i32(0).i32(reason).opaque(&data).0;
                }
                let out_of_time = start.elapsed() >= Duration::from_millis(io as u64);
                if out_of_time && d.late.is_some() {
                    d.arrived_late = d.late.take();
                    d.dead.push(link);
                }
                drop(d);
                if out_of_time {
                    break Xdr::new().i32(IO_TIMEOUT).i32(0).opaque(&[]).0;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        DEVICE_READSTB => Xdr::new().i32(0).u32(0).0,
        DEVICE_CLEAR => {
            let mut d = device.lock().unwrap();
            d.incoming.clear();
            d.outgoing.clear();
            d.arrived_late = None;
            counts.clears.fetch_add(1, Ordering::SeqCst);
            Xdr::new().i32(0).0
        }
        DESTROY_LINK => {
            counts.closed.fetch_add(1, Ordering::SeqCst);
            Xdr::new().i32(0).0
        }
        _ => Xdr::new().i32(8).0,
    })
}
