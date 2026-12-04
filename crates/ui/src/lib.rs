//! vn-personal's interface.
//!
//! The window draws a [`World`] and returns [`Action`]s. It never reads a file, starts a
//! process or opens a socket; the shell does those things and hands the result back.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod action;
pub mod app;
pub mod brand;
pub mod fonts;
pub mod icons;
pub mod modal;
pub mod pages;
pub mod theme;
pub mod widgets;
pub mod world;

pub use action::{Action, Page};
pub use app::Window;
pub use world::World;
