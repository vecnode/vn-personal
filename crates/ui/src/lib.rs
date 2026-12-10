//! vn-personal's interface.
//!
//! The window draws a [`World`] and returns [`Action`]s. It never reads a file, starts a
//! process or opens a socket; the shell does those things and hands the result back.
//!
//! The widgets, the icons, the fonts and the theme are the suite's, not
//! this application's: they are re-exported here under the names the pages already use, so
//! `crate::widgets::card` is `vn_ui::widgets::card` and there is one copy of each in the
//! build. What stays local is [`look`] — the brand — and the pages.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod action;
pub mod app;
pub mod look;
pub mod markdown;
pub mod pages;
pub mod preview;
pub mod world;

pub use vn_ui::{brand, fonts, icons, theme, widgets};

pub use action::{Action, Page};
pub use app::Window;
pub use world::World;
