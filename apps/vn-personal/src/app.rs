//! The eframe shell: it owns the world, the worker and the one window.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use vn_core::log::Level;
use vnp_core::settings::AppConfig;
use vnp_core::state::{JobOutcome, Notice, Tone};
use vnp_ui::action::Action;
use vnp_ui::{Page, Window, World};

use crate::worker::{Event, Worker};
use vnp_host::instance::InstanceGuard;
use vnp_host::paths::Paths;
use vnp_host::store;

/// The window's application.
pub struct App {
    window: Window,
    world: World,
    worker: Worker,
    guard: Option<InstanceGuard>,
    started: Instant,
    config_error: Option<String>,
    data_dir: PathBuf,
}

impl App {
    /// Build the window from the configuration and start the worker.
    #[must_use]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Paths,
        config: AppConfig,
        page: Option<Page>,
        guard: Option<InstanceGuard>,
        config_error: Option<String>,
    ) -> Self {
        let mut world = World::default();
        world.settings = config.clone();
        world.paths = vnp_ui::world::PathsView {
            config: paths.config_file.display().to_string(),
            data: paths.data_dir.display().to_string(),
            repo: paths.repo_root.as_ref().map(|path| path.display().to_string()),
            library: paths.library_dir.as_ref().map(|path| path.display().to_string()),
            desktop: paths.desktop.display().to_string(),
            output: paths.output_dir.display().to_string(),
            downloads: paths.downloads_dir.display().to_string(),
        };
        world.version = env!("CARGO_PKG_VERSION").to_owned();
        world.today = vn_core::time::date_unix(store::now_unix());
        world.error = config_error.clone();

        // The suite's logger writes one file under the data folder, honours RUST_LOG's
        // per-module directives and rotates it. The Log page is a view over what it
        // wrote: the writer owns the thread, the view only reads what has arrived.
        let log = vn_platform::log::init(
            "vn-personal",
            &paths.log_dir,
            if cfg!(debug_assertions) { "debug" } else { "info" },
        )
        .ok();
        let mut window = Window::new(&cc.egui_ctx, &world, vn_shell::logs::Logs::new(log));
        window.log(record(
            Level::Info,
            format!("vn-personal {} started", env!("CARGO_PKG_VERSION")),
        ));
        if let Some(problem) = &config_error {
            window.log(record(Level::Error, problem.clone()));
        }
        if let Some(page) = page {
            window.set_page(page);
        }
        let data_dir = paths.data_dir.clone();
        let worker = Worker::spawn(paths, config);
        Self {
            window,
            world,
            worker,
            guard,
            started: Instant::now(),
            config_error,
            data_dir,
        }
    }

    fn drain(&mut self) {
        while let Some(event) = self.worker.try_recv() {
            self.apply(event);
        }
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::Sys(load) => self.world.system = load,
            Event::Git(load) => self.world.git = load,
            Event::Library(load) => self.world.library = load,
            Event::ReaderDoc(load) => self.world.reader.doc = load,
            Event::ReaderImage { page, zoom, image } => {
                self.world.reader.page = page;
                self.world.reader.zoom = zoom;
                self.world.reader.image = image;
            }
            Event::Downloads(load) => self.world.downloads = load,
            Event::DocProc(load) => self.world.docproc = load,
            Event::DocProcPrompt(prompt) => self.world.docproc_prompt = Some(*prompt),
            Event::DocProcPromptClear => self.world.docproc_prompt = None,
            Event::DownloadStarted => {
                self.world.download.running = true;
                self.world.download.received = 0;
                self.world.download.total = None;
                self.world.download.file = None;
                self.world.download.error = None;
            }
            Event::DownloadProgress { received, total } => {
                self.world.download.running = true;
                self.world.download.received = received;
                self.world.download.total = total;
            }
            Event::DownloadFinished { file, error } => {
                self.world.download.running = false;
                self.world.download.file = file;
                self.world.download.error = error;
            }
            Event::Probe(load) => self.world.probe = load,
            Event::Bib(state) => self.world.bib = state,
            Event::Ai(status) => {
                if self.world.ai.selected.is_none()
                    && let vnp_core::state::AiStatus::Ready { models, .. } = &status
                {
                    self.world.ai.selected = models
                        .iter()
                        .find(|model| model.tools)
                        .or_else(|| models.first())
                        .map(|model| model.name.clone());
                }
                self.world.ai.status = status;
            }
            Event::AiSelected(model) => self.world.ai.selected = model,
            Event::AiPulling(model) => self.world.ai.pulling = model,
            Event::ChatStart(model) => {
                self.world.ai.chat.apply(vnp_chat::Delta::Started(model));
            }
            Event::ChatContent(piece) => {
                self.world.ai.chat.apply(vnp_chat::Delta::Content(piece));
            }
            Event::ChatThinking(piece) => {
                self.world.ai.chat.apply(vnp_chat::Delta::Thinking(piece));
            }
            Event::ChatTool(tool) => {
                self.world.ai.chat.apply(vnp_chat::Delta::Tool(tool));
            }
            Event::ChatStats(tokens) => {
                self.world.ai.chat.apply(vnp_chat::Delta::Tokens(tokens));
            }
            Event::ChatAppend(turn) => {
                self.world.ai.chat.apply(vnp_chat::Delta::Finished(turn));
            }
            Event::ChatClear => {
                self.world.ai.chat.apply(vnp_chat::Delta::Cleared);
            }
            Event::ChatBusy(busy) => {
                self.world.ai.busy = busy;
                if !busy {
                    // A turn that died before it could be appended must not leave a
                    // half-written answer on the page for ever.
                    self.world.ai.chat.apply(vnp_chat::Delta::Aborted);
                }
            }
            Event::JobStarted(row) => {
                self.window
                    .log(record(Level::Info, format!("job started: {}", row.label)));
                self.world.jobs.push(row);
                let finished = self.world.jobs.iter().filter(|job| !job.is_running()).count();
                if finished > 40 {
                    self.world.jobs.retain(|job| job.is_running());
                }
            }
            Event::JobFinished(id, outcome) => {
                let level = if outcome.is_failure() {
                    Level::Error
                } else {
                    Level::Info
                };
                self.window
                    .log(record(level, format!("{id} {}", outcome.label())));
                if let Some(job) = self.world.jobs.iter_mut().find(|job| job.id == id) {
                    job.outcome = Some(outcome.clone());
                }
                if let JobOutcome::Failed(reason) = outcome {
                    self.world.notice = Some(Notice {
                        text: reason,
                        tone: Tone::Danger,
                    });
                }
            }
            Event::Line(entry) => self.world.output.push(entry),
            Event::Notice(text, tone) => {
                let level = match tone {
                    Tone::Danger => Level::Error,
                    Tone::Warn => Level::Warn,
                    _ => Level::Info,
                };
                self.window.log(record(level, text.clone()));
                self.world.notice = Some(Notice { text, tone });
            }
            Event::Config(config) => {
                self.world.settings = *config;
                self.window.apply_config(&self.world.settings);
            }
            Event::Net { lines, running } => {
                self.world.net.lines = lines;
                self.world.net.running = running;
            }
            Event::NetLine(line) => {
                self.world.net.lines.push(line);
                if self.world.net.lines.len() > 2_000 {
                    self.world.net.lines.drain(0..500);
                }
            }
            Event::NetChecking(checking) => self.world.net.checking = checking,
            Event::NetCheck(report) => {
                self.world.net.checking = false;
                self.world.net.internet = Some(report);
            }
            Event::Dependencies(found) => self.world.dependencies = Some(found),
            Event::Peripherals(devices) => self.world.peripherals = Some(devices),
            Event::ClearOutput => self.world.output.clear(),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain();
        // A second launch cannot show a second window. It leaves a wake file; the first
        // window sees it here and comes forward. Without this the second process exits
        // silently, which looks exactly like "the application does not start".
        if vnp_host::instance::take_wake(&self.data_dir) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if let Some(notice) = &self.world.notice {
            let _ = notice;
        }
        let actions = self.window.show(ui, &self.world);
        for action in actions {
            if matches!(action, Action::SetPage(Page::Activity)) {
                self.world.output.unread = 0;
            }
            if matches!(action, Action::DismissNotice) {
                self.world.notice = None;
                continue;
            }
            match &action {
                Action::CopyText(text) => {
                    ui.ctx().copy_text(text.clone());
                    self.world.notice = Some(Notice {
                        text: "Copiado.".to_owned(),
                        tone: Tone::Ok,
                    });
                }
                Action::Quit => {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => self.worker.send(action),
            }
        }

        // The worker cannot wake the frame by itself: a channel receive is not an egui
        // event. Polling four times a second while busy, once a second when quiet, keeps
        // the window current without animating it.
        let busy = self.world.busy()
            || self.world.net.running
            || self.world.ai.busy
            || self.world.ai.pulling.is_some();
        // A streamed answer is drawn from a channel, so the frame has to come back for the
        // next piece; thirty times a second reads as writing rather than as chunks.
        let interval = if self.world.ai.chat.is_writing() {
            Duration::from_millis(33)
        } else if busy || self.started.elapsed() < Duration::from_secs(3) {
            Duration::from_millis(120)
        } else {
            Duration::from_millis(800)
        };
        ui.ctx().request_repaint_after(interval);
        let _ = (&self.guard, &self.config_error);
    }
}

/// One record for the Log page.
///
/// The clock and the module live in the shell, not in `vnp-ui`: the logger's file and the
/// push view are two windows onto the same line, and both are written where the machine
/// is. The target is the `vn_personal` module, the same one a `log::info!` from this crate
/// would carry.
fn record(level: Level, message: impl Into<String>) -> vn_core::log::Record {
    vn_core::log::Record::new(
        vn_platform::store::now_unix_millis(),
        level,
        "vn_personal",
        message,
    )
}
