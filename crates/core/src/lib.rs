//! vn-personal's domain.
//!
//! Everything here is deterministic and total: the same inputs produce the same outputs,
//! nothing reads a file, starts a process or opens a socket, and anything that needs
//! "now" takes it as a parameter. The command lines live here as data, so the interface
//! can name an application without ever seeing a docker flag.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod apps;
pub mod dependencies;
pub mod docker;
pub mod downloads;
pub mod library;
pub mod mcp;
pub mod net;
pub mod output;
pub mod peripherals;
pub mod scripts;
pub mod settings;
pub mod state;
pub mod system;
pub mod time;
