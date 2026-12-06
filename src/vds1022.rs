//! The OWON VDS1022 / VDS1022i: its driver is `ownoscope_instruments::owon_vds`; here
//! the program's settings are turned into what it takes (`crate::setup`), and the
//! tests that check its commands and recorded sessions against the program's
//! settings.

pub use ownoscope_instruments::owon_vds::*;

#[cfg(test)]
pub mod blocks;
#[cfg(test)]
mod commands;
