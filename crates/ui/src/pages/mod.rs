//! The fourteen pages.
//!
//! A page draws and returns what it wants done. It never writes: the shell carries the
//! actions out and the next frame draws the result.

mod apps;
mod home;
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
        Page::Apps => apps::applications(window, ui, world),
        Page::Docker => apps::docker(window, ui, world),
        Page::Documents => apps::documents(window, ui, world),
        Page::Downloads => apps::downloads(window, ui, world),
        Page::Process => apps::process(window, ui, world),
        Page::Ai => tools::ai(window, ui, world),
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

/// The pill an application state reads as.
pub(crate) fn app_state_pill(ui: &mut Ui, state: vnp_core::state::AppRunState) {
    use crate::widgets::{Tone, pill};
    use vnp_core::state::AppRunState;
    let tone = match state {
        AppRunState::Ready | AppRunState::Running => Tone::Ok,
        AppRunState::Building => Tone::Warn,
        AppRunState::Stopped => Tone::Slate,
        AppRunState::Absent | AppRunState::Unknown => Tone::Na,
    };
    pill(ui, state.label(), tone);
}
