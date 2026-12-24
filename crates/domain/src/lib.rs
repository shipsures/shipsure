//! Domain types and state machines for Shipsure. This crate performs no I/O:
//! no network, database, file system or clock access. See docs/BRIEF.md §3–4.
#![forbid(unsafe_code)]

pub mod ids;
pub mod model;
pub mod net;
pub mod permission;
pub mod preview;
pub mod role;
pub mod secrets;
pub mod session;
pub mod stack;

pub use permission::{Access, Permission};
pub use role::Role;
