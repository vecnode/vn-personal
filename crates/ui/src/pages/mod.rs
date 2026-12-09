//! The thirteen pages.
//!
//! A page draws and returns what it wants done. It never writes: the shell carries the
//! actions out and the next frame draws the result.

mod apps;
mod home;
pub(crate) mod ollama;
mod processar;
mod support;
mod tools;

use egui::Ui;

use crate::action::{Action, Page};
use crate::app::Window;
use crate::world::World;

/// Draw the page the window is showing.
pub fn show(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    match window.page {
        Page::Overview => home::overview(window, ui, world),
        Page::Activity => home::activity(window, ui, world),
        Page::Documents => apps::documents(window, ui, world),
        Page::Downloads => apps::downloads(window, ui, world),
        Page::Process => apps::process(window, ui, world),
        Page::Ai => ollama::ai(window, ui, world),
        Page::Bibliography => tools::bibliography(window, ui, world),
        Page::Network => tools::network(window, ui, world),
        Page::System => tools::system(window, ui, world),
        Page::Tasks => tools::tasks(window, ui, world),
        // The live log is drawn by the window itself, over `vn_shell::logs::Logs`.
        Page::Log => Vec::new(),
        Page::Settings => support::settings(window, ui, world),
        Page::About => support::about(window, ui, world),
    }
}
