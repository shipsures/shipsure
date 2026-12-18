//! Domain types and state machines for Shipsure. This crate performs no I/O:
//! no network, database, file system or clock access. See docs/BRIEF.md §3–4.
#![forbid(unsafe_code)]

pub mod permission;
pub mod session;

pub use permission::Permission;
