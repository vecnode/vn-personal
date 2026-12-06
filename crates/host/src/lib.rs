//! vn-personal's world.
//!
//! The only crate that reads the machine or writes to it. What the suite already owns is
//! delegated: processes are `vn_platform::runner`, files and locks are `vn_platform`,
//! folders are `vn_platform::paths` and the machine's snapshot is `vn_sys`.
//!
//! Three modules stay here on purpose, and they are the half a TLS-free application has to
//! own: [`ollama`] is a plain-HTTP/1.1 loopback client over `std::net::TcpStream` with no
//! TLS, proxy, redirect or cookie jar; [`media`] owns the one `rustls` client, and
//! [`github`] lists a public account through it and parses the answer with `serde_json`
//! rather than by a shell; [`connectivity`] answers "is this machine on the internet?" with
//! a name lookup and a TCP handshake, not a raw socket, a ping or a bundled HTTP stack.
//! None of them adds a dependency to the tree.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod bib;
pub mod browser;
pub mod connectivity;
pub mod dependencies;
pub mod docproc;
pub mod downloads;
pub mod git;
pub mod github;
pub mod instance;
pub mod library;
pub mod media;
pub mod net;
pub mod ollama;
pub mod paths;
pub mod peripherals;
pub mod reader;
pub mod runner;
pub mod store;
pub mod sys;
pub mod tray;
