//! The instrument layer of OWNO Scope: what the program reaches scopes through
//! (ARCHITECTURE.md). For now the transports and the time they go by; the drivers
//! follow.

pub mod clock;
pub mod link;
pub mod usb;

/// Bytes as hexadecimal pairs, for the log and for messages.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}
