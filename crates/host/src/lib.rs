//! vn-personal's world.
//!
//! The only crate that reads the machine or writes to it: processes, Docker, the
//! loopback Ollama endpoint, git, RustScan, the library and the Desktop, Zotero, the
//! configuration file and the window's single-instance lock.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod apps;
pub mod bib;
pub mod browser;
pub mod connectivity;
pub mod dependencies;
pub mod docker;
pub mod downloads;
pub mod git;
pub mod github;
pub mod instance;
pub mod library;
pub mod net;
pub mod ollama;
pub mod paths;
pub mod peripherals;
pub mod runner;
pub mod scripts;
pub mod store;
pub mod sys;
pub mod tray;
