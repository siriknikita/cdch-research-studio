//! CDCH Research Studio: native desktop interface (Slint) over `studio-core` and Ferris.
//!
//! The library target exists so integration tests can drive the real interface and
//! controller; the binary in `main.rs` only parses arguments and starts the event loop.

// `deny`, not `forbid`: the Slint-generated code locally allows unsafe for its vtables.
#![deny(unsafe_code)]

slint::include_modules!();

pub mod compare;
pub mod controller;
pub mod dialogs;
pub mod difference;
pub mod executor;
pub mod selftest;
pub mod simple;
pub mod single;
pub mod util;

pub use controller::{Controller, ControllerOptions};
pub use executor::ExecMode;
