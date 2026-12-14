//! The instrument layer of OWNO Scope: what the program reaches scopes through
//! (ARCHITECTURE.md): the `Scope` interface and how drivers are found and started,
//! the transports and the time they go by; and the drivers (`owon_vds`, `owno_scpi`
//! for another OWNO Scope's server, `sds1104xe` for Siglent's SDS1104X-E, and `mock_scpi` for the mock SCPI scope).

pub mod client;
pub mod clock;
pub mod driver;
pub mod generators;
pub mod hislip;
pub mod lan;
pub mod link;
pub mod lock;
pub mod mock_scpi;
pub mod owno_scpi;
pub mod owon_vds;
pub mod registry;
pub mod scope;
pub mod scpi;
pub mod sds1104xe;
pub mod transport;
pub mod usb;
pub mod usbtmc;
pub mod vxi11;

/// Bytes as hexadecimal pairs, for the log and for messages.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}
