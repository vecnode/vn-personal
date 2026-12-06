//! The window: the suite's chrome, vn-personal's pages, and the two modals that are
//! application content.
//!
//! The top bar, the rail, the page header, the notice and the theme switch are
//! [`vn_shell::chrome::Chrome`]'s. This file supplies what the chrome needs from the
//! application — a badge count per page, the live status, the filter fields, the notice —
//! and draws the pages. The confirm dialog and the container-log dialog stay here: they
//! are about this application's data, not about where a window's chrome goes.

use std::cell::RefCell;

use egui::{RichText, Sense, Vec2};
use vn_shell::chrome::{Chrome, ShellEvent, View};
use vn_shell::logs::Logs;
use vn_shell::meta::AppMeta;
use vn_shell::prefs::WindowPrefs;
use vn_ui::labels::Labels;

use vnp_core::apps::AppId;
use vnp_core::settings::{AppConfig, Theme};

use crate::action::{Action, Page};
use crate::fonts;
use crate::look;
use crate::pages;
use crate::theme;
use crate::widgets::{self, Tone};
use crate::world::World;

/// The one word this window changes on the modal surface: the close chip.
const MODAL_LABELS: Labels = Labels {
    close: "fechar",
    ..Labels::ENGLISH
};

/// A destructive action waiting for its word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    /// Stop one application.
    StopApp(AppId),
    /// Restart one application.
    RestartApp(AppId),
    /// Start Docker.
    StartDocker,
    /// Prune Docker.
    DockerPrune,
    /// Stop every container.
    DockerStopAll,
    /// Remove every container.
    DockerRemoveContainers,
    /// Remove every image.
    DockerRemoveImages,
    /// Run a script that changes the machine.
    Task(String),
}

impl Confirm {
    /// The dialog's title.
    #[must_use]
    pub fn title(&self) -> String {
        match self {
            Self::StopApp(id) => format!("Stop {}?", id.title()),
            Self::RestartApp(id) => format!("Restart {}?", id.title()),
            Self::StartDocker => "Start Docker?".to_owned(),
            Self::DockerPrune => "Prune Docker?".to_owned(),
            Self::DockerStopAll => "Stop every container?".to_owned(),
            Self::DockerRemoveContainers => "Remove every container?".to_owned(),
            Self::DockerRemoveImages => "Remove every image?".to_owned(),
            Self::Task(name) => format!("Run {name}?"),
        }
    }

    /// The sentence that says exactly what will happen.
    #[must_use]
    pub fn sentence(&self) -> String {
        match self {
            Self::StopApp(id) => format!(
                "docker stop {} — the container is kept, so it can be opened again.",
                id.container_name()
            ),
            Self::RestartApp(id) => format!(
                "Stop and open {} again. Its data stays where it is.",
                id.title()
            ),
            Self::StartDocker => "Start Docker Desktop (or the daemon) for this machine.".to_owned(),
            Self::DockerPrune => "docker system prune -af — every stopped container, unused image and build cache goes. This cannot be undone.".to_owned(),
            Self::DockerStopAll => "docker stop on every running container on this machine, not just this application's.".to_owned(),
            Self::DockerRemoveContainers => "docker rm -f on every container on this machine. Every container's writable layer is lost.".to_owned(),
            Self::DockerRemoveImages => "docker rmi -f on every image on this machine. Every image has to be pulled or built again.".to_owned(),
            Self::Task(name) => format!("Run the allow-listed script '{name}'."),
        }
    }

    /// Whether the person must type `yes`.
    #[must_use]
    pub fn needs_word(&self) -> bool {
        matches!(
            self,
            Self::DockerPrune
                | Self::DockerStopAll
                | Self::DockerRemoveContainers
                | Self::DockerRemoveImages
                | Self::Task(_)
        )
    }

    /// The action the confirmation carries out.
    #[must_use]
    pub fn action(&self) -> Action {
        match self {
            Self::StopApp(id) => Action::StopApp(*id),
            Self::RestartApp(id) => Action::RestartApp(*id),
            Self::StartDocker => Action::StartDocker,
            Self::DockerPrune => Action::DockerPrune,
            Self::DockerStopAll => Action::DockerStopAll,
            Self::DockerRemoveContainers => Action::DockerRemoveContainers,
            Self::DockerRemoveImages => Action::DockerRemoveImages,
            Self::Task(name) => Action::RunTask(name.clone()),
        }
    }
}

/// What the shell tells the chrome about vn-personal.
fn meta() -> AppMeta {
    AppMeta {
        brand: look::BRAND,
        app_id: "vn-personal",
        version: env!("CARGO_PKG_VERSION"),
    }
}

/// The window's own state: what is on screen, not what is true about the machine.
pub struct Window {
    /// Which page is showing.
    pub page: Page,
    /// The palette the settings file asked for.
    pub dark: bool,
    /// The suite's chrome, built on the first frame and kept afterwards.
    chrome: Option<Chrome>,
    /// The application's own log, drawn on [`Page::Log`].
    logs: Logs,
    /// The activity filter.
    pub output_filter: String,
    /// The library filter.
    pub library_filter: String,
    /// The chat composer.
    pub chat_input: String,
    /// The model-download field.
    pub pull_input: String,
    /// The network target field.
    pub net_target: String,
    /// Whether the network page shows RustScan's raw output.
    pub net_raw: bool,
    /// The accounts the GitHub backup asks for.
    pub github_owners: String,
    /// Whether the activity page follows new lines.
    pub follow: bool,
    /// The configuration being edited on the settings page.
    pub settings: AppConfig,
    settings_loaded: bool,
    /// A destructive action waiting for its word.
    pub confirm: Option<Confirm>,
    /// What the person typed into the confirmation.
    pub confirm_word: String,
    /// The container whose logs are open.
    pub logs_for: Option<String>,
    /// The reader's last uploaded page.
    pub reader_texture: Option<egui::TextureHandle>,
    /// The document, page and zoom the texture belongs to.
    pub reader_texture_key: Option<(String, usize, u32)>,
    /// Whether the reader shows the page's text beside the image.
    pub reader_text: bool,
    /// The Markdown file or folder to convert.
    pub docproc_input: String,
    /// The paper size the converter uses.
    pub docproc_paper: vnp_core::docproc::Paper,
    /// The body size, in points.
    pub docproc_font: u8,
    /// The margin, in millimetres.
    pub docproc_margin: u16,
    /// Whether links print black.
    pub docproc_black_links: bool,
}

impl Window {
    /// Build the window, install the suite's typefaces and keep the log view it was given.
    ///
    /// `logs` is built by the shell from the logger `main` installed: the view reads what
    /// the writer has already written, so a window left on the Log page costs two frames a
    /// second and never opens a file on a paint pass.
    #[must_use]
    pub fn new(ctx: &egui::Context, world: &World, logs: Logs) -> Self {
        fonts::install(ctx);
        let dark = world.settings.ui.theme.is_dark();
        theme::install(ctx, look::BRAND);
        theme::apply(ctx, dark);
        let page = Page::from_slug(&world.settings.ui.last_page).unwrap_or_default();
        Self {
            page,
            dark,
            chrome: None,
            logs,
            output_filter: String::new(),
            library_filter: String::new(),
            chat_input: String::new(),
            pull_input: String::new(),
            net_target: String::new(),
            net_raw: false,
            github_owners: String::new(),
            follow: true,
            settings: world.settings.clone(),
            settings_loaded: true,
            confirm: None,
            confirm_word: String::new(),
            logs_for: None,
            reader_texture: None,
            reader_texture_key: None,
            reader_text: false,
            docproc_input: String::new(),
            docproc_paper: vnp_core::docproc::Paper::default(),
            docproc_font: 11,
            docproc_margin: 25,
            docproc_black_links: false,
        }
    }

    /// Show a page without waiting for a click.
    ///
    /// The chrome is rebuilt from this page, so `--page` opens the window on it even when
    /// the settings file remembers another one.
    pub fn set_page(&mut self, page: Page) {
        self.page = page;
        self.chrome = None;
    }

    /// Take the configuration the shell just read or saved.
    pub fn apply_config(&mut self, config: &AppConfig) {
        self.settings = config.clone();
        self.settings_loaded = true;
        let dark = config.ui.theme.is_dark();
        if dark != self.dark {
            // The chrome owns the palette it is drawing, and it applies a change on the
            // frame it hears one. Rebuilding is how a theme chosen on the Settings page
            // reaches it, and it opens again on the page that is showing.
            self.dark = dark;
            self.chrome = None;
        }
    }

    /// Keep one record for the Log page.
    ///
    /// The page draws `vn_shell::logs::Logs`, which normally reads the logger the shell
    /// installed. Nothing in the foundation emits an ordinary record — it logs panics and
    /// nothing else — so the shell hands it the window's own life: a launch, a notice, a
    /// job starting and finishing. The record is built by the shell, where the clock and
    /// the machine's folders live; this crate only keeps it.
    pub fn log(&mut self, record: vn_core::log::Record) {
        self.logs.push(record);
    }

    /// Draw one frame and return what the person asked for.
    pub fn show(&mut self, root: &mut egui::Ui, world: &World) -> Vec<Action> {
        let ctx = root.ctx().clone();
        if !self.settings_loaded {
            self.settings = world.settings.clone();
            self.settings_loaded = true;
        }

        if self.chrome.is_none() {
            let prefs = WindowPrefs {
                screen: self.page.slug().to_owned(),
                dark: self.dark,
            };
            self.chrome = Some(Chrome::new(meta(), self.page, &prefs));
        }
        let Some(mut chrome) = self.chrome.take() else {
            return Vec::new();
        };

        // The header's filter fields and the page's own drawing both need the strings, and
        // the page callback needs `&mut self` as well. The strings are moved out for the
        // frame, edited through a cell by the header, and handed back to the page before
        // it draws — so a keystroke filters the same frame it is typed.
        let header_page = Page::from_slug(chrome.screen_slug()).unwrap_or(self.page);
        let output_filter = RefCell::new(std::mem::take(&mut self.output_filter));
        let library_filter = RefCell::new(std::mem::take(&mut self.library_filter));

        let counts: Vec<Option<usize>> = Page::ALL
            .iter()
            .map(|page| self.count_for(*page, world))
            .collect();
        let badges = |page: Page| {
            Page::ALL
                .iter()
                .position(|candidate| *candidate == page)
                .and_then(|index| counts[index])
        };
        let status = |ui: &mut egui::Ui| status_line(ui, world);
        let header_tools = |ui: &mut egui::Ui| match header_page {
            Page::Activity => {
                ui.add(
                    egui::TextEdit::singleline(&mut *output_filter.borrow_mut())
                        .hint_text("Filtrar…")
                        .desired_width(220.0)
                        .margin(egui::Margin::symmetric(9, 5)),
                );
            }
            Page::Documents => {
                ui.add(
                    egui::TextEdit::singleline(&mut *library_filter.borrow_mut())
                        .hint_text("Procurar…")
                        .desired_width(240.0)
                        .margin(egui::Margin::symmetric(9, 5)),
                );
            }
            _ => {}
        };

        let mut actions = Vec::new();
        let output = {
            let view = View::<Page> {
                badges: Some(&badges),
                status: Some(&status),
                header_tools: Some(&header_tools),
                busy: world.busy(),
                notice: world.notice.clone(),
            };
            let mut page = |ui: &mut egui::Ui, screen: Page| {
                self.page = screen;
                self.output_filter = output_filter.borrow().clone();
                self.library_filter = library_filter.borrow().clone();
                if screen == Page::Log {
                    self.logs.show(ui);
                    Vec::new()
                } else {
                    pages::show(self, ui, world)
                }
            };
            chrome.show(root, &view, &mut page)
        };
        self.output_filter = output_filter.into_inner();
        self.library_filter = library_filter.into_inner();

        for event in output.events {
            match event {
                ShellEvent::SetScreen(page) => {
                    self.page = page;
                    actions.push(Action::SetPage(page));
                }
                ShellEvent::SetDark(dark) => {
                    self.dark = dark;
                    actions.push(Action::SetTheme(if dark { Theme::Dark } else { Theme::Light }));
                }
                ShellEvent::DismissNotice => actions.push(Action::DismissNotice),
            }
        }
        actions.extend(output.actions);

        // Application content, not chrome: drawn after the frame so a dialog sits over the
        // page it is about.
        self.confirm_modal(&ctx, &mut actions);
        self.logs_modal(&ctx, world, &mut actions);
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) && self.confirm.is_some() {
            self.confirm = None;
            self.confirm_word.clear();
        }

        self.chrome = Some(chrome);
        actions
    }

    /// How many things a page holds, for the rail badge.
    fn count_for(&self, page: Page, world: &World) -> Option<usize> {
        match page {
            Page::Apps => Some(world.apps_running()),
            Page::Docker => match &world.docker {
                vnp_core::state::DockerState::Up { containers, .. } => {
                    Some(containers.iter().filter(|row| row.is_running()).count())
                }
                _ => None,
            },
            Page::Documents => world.library.ready().map(|library| library.docs.len()),
            Page::Ai => world.ai.status.is_up().then(|| world.models().len()),
            Page::Activity => (world.output.unread > 0).then_some(world.output.unread),
            _ => None,
        }
    }

    fn confirm_modal(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(confirm) = self.confirm.clone() else {
            return;
        };
        let mut cancel = false;
        let mut run = false;
        let shown = crate::modal::show_with(
            ctx,
            "confirm",
            &confirm.title(),
            crate::modal::Size::width(480.0),
            &MODAL_LABELS,
            |ui| {
                ui.label(
                    RichText::new(confirm.sentence())
                        .size(theme::BODY_SMALL)
                        .color(theme::palette(ctx).text_2),
                );
                if confirm.needs_word() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Escreve «sim» para confirmar.")
                            .size(theme::CAPTION)
                            .color(theme::palette(ctx).text_3),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.confirm_word)
                            .hint_text("sim")
                            .desired_width(f32::INFINITY),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, "Cancelar").clicked() {
                        cancel = true;
                        ui.close();
                    }
                    let enabled = !confirm.needs_word() || self.confirm_word.trim() == "sim";
                    if widgets::button_enabled(ui, "Continuar", enabled).clicked() {
                        run = true;
                        ui.close();
                    }
                });
            },
        );
        if run {
            actions.push(confirm.action());
            self.confirm = None;
            self.confirm_word.clear();
            return;
        }
        if shown.closed || cancel {
            self.confirm = None;
            self.confirm_word.clear();
        }
    }

    fn logs_modal(&mut self, ctx: &egui::Context, world: &World, actions: &mut Vec<Action>) {
        let Some(container) = self.logs_for.clone() else {
            return;
        };
        let shown = crate::modal::show_with(
            ctx,
            "logs",
            &format!("Logs · {container}"),
            crate::modal::Size::fixed(760.0, 460.0),
            &MODAL_LABELS,
            |ui| {
                if widgets::button(ui, "Recarregar").clicked() {
                    actions.push(Action::DockerLogs(container.clone()));
                }
                ui.add_space(6.0);
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(360.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(if world.logs_text.is_empty() {
                                    "A ler o registo…"
                                } else {
                                    &world.logs_text
                                })
                                .size(theme::MONO)
                                .monospace()
                                .color(theme::palette(ctx).text_2),
                            )
                            .selectable(true),
                        );
                    });
            },
        );
        if shown.closed {
            self.logs_for = None;
        }
    }
}

/// Ollama and Docker, as the top bar reports them.
fn status_line(ui: &mut egui::Ui, world: &World) {
    // The spinner is the chrome's (`View::busy`); this adds the count beside the dots.
    if world.busy() {
        widgets::caption(ui, &format!("{} em curso", world.running_jobs()));
        ui.add_space(8.0);
    }
    status_dot(
        ui,
        "Ollama",
        world.ai.status.is_up(),
        if world.ai.status.is_up() {
            "ligado"
        } else {
            "desligado"
        },
    );
    ui.add_space(10.0);
    status_dot(
        ui,
        "Docker",
        world.docker.is_up(),
        match &world.docker {
            vnp_core::state::DockerState::Denied { .. } => "sem acesso",
            _ if world.docker.is_up() => "ligado",
            _ => "desligado",
        },
    );
}

fn status_dot(ui: &mut egui::Ui, label: &str, ok: bool, word: &str) {
    let palette = theme::palette(ui.ctx());
    let colour = if ok { palette.ok } else { palette.text_4 };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, colour);
    ui.label(
        RichText::new(format!("{label} · {word}"))
            .size(10.5)
            .color(palette.text_3),
    );
}

/// The tone a state reads as.
#[must_use]
pub fn tone_for(state: vnp_core::state::AppRunState) -> Tone {
    match state {
        vnp_core::state::AppRunState::Ready | vnp_core::state::AppRunState::Running => Tone::Ok,
        vnp_core::state::AppRunState::Building => Tone::Warn,
        vnp_core::state::AppRunState::Stopped => Tone::Slate,
        vnp_core::state::AppRunState::Absent | vnp_core::state::AppRunState::Unknown => Tone::Na,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_record(level: vn_core::log::Level, message: &str) -> vn_core::log::Record {
        vn_core::log::Record::new(1_766_000_000_123, level, "vn_personal", message)
    }

    /// One headless frame of the window on `page`, returning the shapes painted and every
    /// piece of text in them.
    ///
    /// This is the page-open check: the chrome and the page both run against a literal
    /// `World`, with no window, no worker and no file. A page that panics, or that asks the
    /// chrome for something it cannot draw, fails here rather than on a desktop.
    fn frame(page: Page, records: &[vn_core::log::Record]) -> (usize, String) {
        let context = egui::Context::default();
        let world = World::default();
        let mut window = Window::new(&context, &world, Logs::new(None));
        window.set_page(page);
        for record in records {
            window.log(record.clone());
        }
        let mut shapes = 0;
        let mut text = String::new();
        // Two passes: `set_fonts` takes effect on the pass after it is called, exactly as
        // it does in the window.
        for _ in 0..2 {
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                let _ = window.show(ui, &world);
            });
            output.textures_delta.clear();
            shapes = output.shapes.len();
            text = text_of(&output.shapes);
        }
        (shapes, text)
    }

    /// Every string painted in a frame, one per line.
    fn text_of(shapes: &[egui::epaint::ClippedShape]) -> String {
        fn walk(shape: &egui::Shape, out: &mut String) {
            match shape {
                egui::Shape::Text(text) => {
                    out.push_str(text.galley.text());
                    out.push('\n');
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        walk(shape, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = String::new();
        for clipped in shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn every_page_opens_and_draws() {
        for page in Page::ALL {
            let (shapes, _) = frame(*page, &[]);
            assert!(shapes > 0, "`--page {}` drew no shapes", page.slug());
        }
    }

    #[test]
    fn the_log_page_draws_the_live_view() {
        // The Log page is the one page whose body is not in `pages`: it is the shell's
        // `Logs`. A record handed to the window has to appear in it, or the page is a
        // toolbar over nothing.
        let (shapes, text) = frame(
            Page::Log,
            &[a_record(vn_core::log::Level::Info, "the log page is alive")],
        );
        assert!(shapes > 0);
        assert!(text.contains("the log page is alive"), "{text}");
    }
}
