//! The window's shell: the top bar, the rail, the page header and the modals.

use egui::{Align, Align2, Layout, RichText, Sense, Vec2};

use vnp_core::apps::AppId;
use vnp_core::settings::AppConfig;

use crate::action::{Action, Page};
use crate::pages;
use crate::theme;
use crate::widgets::{self, Tone};
use crate::world::World;
use crate::{brand, fonts, icons};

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

/// The strip above the rail and the page.
///
/// It was 58 points: a 32-point tile, two lines of type and a chip. The same facts fit on
/// one line — the mark, the name, the two states and the theme — in 18, which is 70% less,
/// and the page starts where the eye expects it.
const TOP_BAR_HEIGHT: f32 = 18.0;

/// The window's own state: what is on screen, not what is true about the machine.
pub struct Window {
    /// Which page is showing.
    pub page: Page,
    /// The palette in force.
    pub dark: bool,
    applied_dark: Option<bool>,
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
    /// The page the content was last laid out on, so a page change starts at its top.
    last_shown: Option<Page>,
    /// Frames left in which the content is pinned to the top while its layout settles.
    reset_scroll: u8,
}

impl Window {
    /// Build the window and install the suite's typefaces.
    #[must_use]
    pub fn new(ctx: &egui::Context, world: &World) -> Self {
        fonts::install(ctx);
        let dark = world.settings.ui.theme.is_dark();
        theme::apply(ctx, dark);
        let page = Page::from_slug(&world.settings.ui.last_page).unwrap_or_default();
        Self {
            page,
            dark,
            applied_dark: Some(dark),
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
            last_shown: None,
            reset_scroll: 4,
        }
    }

    /// Show a page without waiting for a click.
    pub fn set_page(&mut self, page: Page) {
        self.page = page;
        self.reset_scroll = 4;
    }

    /// Take the configuration the shell just read or saved.
    pub fn apply_config(&mut self, config: &AppConfig) {
        self.dark = config.ui.theme.is_dark();
        self.settings = config.clone();
        self.settings_loaded = true;
    }

    /// Draw one frame and return what the person asked for.
    pub fn show(&mut self, root: &mut egui::Ui, world: &World) -> Vec<Action> {
        let ctx = root.ctx().clone();
        if self.applied_dark != Some(self.dark) {
            theme::apply(&ctx, self.dark);
            self.applied_dark = Some(self.dark);
        }
        theme::refresh_window_theme(&ctx);

        if !self.settings_loaded {
            self.settings = world.settings.clone();
            self.settings_loaded = true;
        }

        let mut actions = Vec::new();
        let page_changed = self.last_shown != Some(self.page);
        self.last_shown = Some(self.page);
        if page_changed {
            self.reset_scroll = 4;
        }
        self.top_bar(root, world, &mut actions);
        self.rail(root, world, &mut actions);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::palette(&ctx).bg)
                    .inner_margin(egui::Margin::symmetric(theme::CONTENT_MARGIN as i8, 16)),
            )
            .show(root, |ui| {
                let mut scroll = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(self.page.slug());
                if self.reset_scroll > 0 {
                    scroll = scroll.vertical_scroll_offset(0.0);
                    self.reset_scroll -= 1;
                }
                scroll.show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(theme::CONTENT_MAX_WIDTH));
                    self.page_header(ui, world, &mut actions);
                    actions.extend(pages::show(self, ui, world));
                });
            });

        self.notice(&ctx, world, &mut actions);
        self.confirm_modal(&ctx, &mut actions);
        self.logs_modal(&ctx, world, &mut actions);
        self.keyboard(&ctx);
        actions
    }

    fn top_bar(&mut self, root: &mut egui::Ui, world: &World, actions: &mut Vec<Action>) {
        let palette = theme::palette(root.ctx());
        egui::Panel::top("top")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(palette.surface)
                    .inner_margin(egui::Margin::symmetric(18, 0)),
            )
            .show(root, |ui| {
                // One line, not two: the strip carries a name, two states and a theme,
                // and every point it spends is a point the page does not get.
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.spacing_mut().button_padding = Vec2::new(3.0, 0.0);
                ui.horizontal_centered(|ui| {
                    brand::tile_inline(ui, 14.0);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("vn-personal")
                            .size(11.0)
                            .family(crate::fonts::semibold())
                            .color(palette.text),
                    )
                    .on_hover_text("Documentos, transferências e a máquina.");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let theme_label = if self.dark { "claro" } else { "escuro" };
                        let theme = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(theme_label).size(10.0).color(palette.text_3),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Mudar o tema");
                        if theme.clicked() {
                            self.dark = !self.dark;
                            actions.push(Action::SetTheme(if self.dark {
                                vnp_core::settings::Theme::Dark
                            } else {
                                vnp_core::settings::Theme::Light
                            }));
                        }
                        ui.add_space(10.0);
                        if world.busy() {
                            ui.add(egui::Spinner::new().size(10.0));
                            ui.label(
                                RichText::new(format!("{} em curso", world.running_jobs()))
                                    .size(9.5)
                                    .color(palette.text_3),
                            );
                            ui.add_space(10.0);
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
                    });
                });
            });
    }

    fn rail(&mut self, root: &mut egui::Ui, world: &World, actions: &mut Vec<Action>) {
        let palette = theme::palette(root.ctx());
        egui::Panel::left("rail")
            .resizable(false)
            .exact_size(theme::SIDEBAR_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(palette.surface)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(root, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                rail_foot(ui, world);

                let mut previous_group = "";
                for page in Page::ALL {
                    if page.group() != previous_group {
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            widgets::micro_label(ui, page.group(), palette.text_4);
                        });
                        ui.add_space(2.0);
                        previous_group = page.group();
                    }
                    let count = self.count_for(page, world);
                    if self.nav(ui, page, count).clicked() {
                        self.page = page;
                        self.output_filter.clear();
                        self.library_filter.clear();
                        actions.push(Action::SetPage(page));
                    }
                }
            });
    }

    fn nav(&self, ui: &mut egui::Ui, page: Page, count: Option<usize>) -> egui::Response {
        let palette = theme::palette(ui.ctx());
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
        let selected = self.page == page;
        if selected {
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::ZERO, palette.accent_bg);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                egui::CornerRadius::ZERO,
                palette.accent,
            );
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::ZERO, palette.surface_2);
        }
        let colour = if selected { palette.accent } else { palette.text_2 };
        icons::draw(
            ui.painter(),
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 18.0, rect.center().y - 7.5),
                Vec2::splat(15.0),
            ),
            if selected { palette.accent } else { palette.text_4 },
            page_icon(page),
        );
        ui.painter().text(
            egui::pos2(rect.left() + 43.0, rect.center().y),
            Align2::LEFT_CENTER,
            page.label(),
            egui::FontId::proportional(13.0),
            colour,
        );
        if let Some(count) = count.filter(|count| *count > 0) {
            let galley = ui.painter().layout_no_wrap(
                count.to_string(),
                egui::FontId::proportional(theme::MICRO),
                palette.text_3,
            );
            let size = galley.size() + Vec2::new(14.0, 4.0);
            let badge = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 18.0 - size.x, rect.center().y - size.y / 2.0),
                size,
            );
            ui.painter()
                .rect_filled(badge, egui::CornerRadius::same(10), palette.surface_3);
            ui.painter()
                .galley(badge.min + Vec2::new(7.0, 2.0), galley, palette.text_3);
        }
        response.on_hover_text(page.subtitle())
    }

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

    fn page_header(&mut self, ui: &mut egui::Ui, _world: &World, actions: &mut Vec<Action>) {
        let palette = theme::palette(ui.ctx());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new(self.page.label())
                        .size(theme::PAGE_HEADING)
                        .family(crate::fonts::semibold())
                        .color(palette.text),
                );
                ui.label(
                    RichText::new(self.page.subtitle())
                        .size(theme::PAGE_SUBTITLE)
                        .color(palette.text_3),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.set_max_height(40.0);
                match self.page {
                    Page::Activity => {
                        let filter = ui.add(
                            egui::TextEdit::singleline(&mut self.output_filter)
                                .hint_text("Filtrar…")
                                .desired_width(220.0)
                                .margin(egui::Margin::symmetric(9, 5)),
                        );
                        let _ = filter;
                    }
                    Page::Documents => {
                        let _ = ui.add(
                            egui::TextEdit::singleline(&mut self.library_filter)
                                .hint_text("Procurar…")
                                .desired_width(240.0)
                                .margin(egui::Margin::symmetric(9, 5)),
                        );
                    }
                    _ => {
                        let _ = actions;
                    }
                }
            });
        });
        ui.add_space(10.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            egui::Stroke::new(1.0, palette.border),
        );
        ui.add_space(16.0);
    }

    fn notice(&mut self, ctx: &egui::Context, world: &World, actions: &mut Vec<Action>) {
        let Some(notice) = &world.notice else {
            return;
        };
        let palette = theme::palette(ctx);
        let (foreground, background, border) = match notice.tone {
            vnp_core::state::NoticeTone::Ok => (palette.ok, palette.ok_bg, palette.ok_border),
            vnp_core::state::NoticeTone::Danger => (palette.danger, palette.danger_bg, palette.danger_border),
            vnp_core::state::NoticeTone::Info => (palette.text_2, palette.surface, palette.border),
        };
        egui::Area::new(egui::Id::unique("notice"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(background)
                    .stroke(egui::Stroke::new(1.0, border))
                    .corner_radius(theme::radius())
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&notice.text)
                                    .size(theme::BODY_SMALL)
                                    .color(foreground),
                            );
                            if widgets::chip(ui, false, "fechar").clicked() {
                                actions.push(Action::DismissNotice);
                            }
                        });
                    });
            });
    }

    fn confirm_modal(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(confirm) = self.confirm.clone() else {
            return;
        };
        let mut cancel = false;
        let mut run = false;
        let shown = crate::modal::show(
            ctx,
            "confirm",
            &confirm.title(),
            crate::modal::Size::width(480.0),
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
        let shown = crate::modal::show(
            ctx,
            "logs",
            &format!("Logs · {container}"),
            crate::modal::Size::fixed(760.0, 460.0),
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

    fn keyboard(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|input| {
            (1..=10).find(|number| input.modifiers.command && input.key_pressed(key_for(*number)))
        });
        if let Some(index) = pressed
            && let Some(page) = Page::ALL.get(index - 1)
        {
            self.page = *page;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Escape)) && self.confirm.is_some() {
            self.confirm = None;
            self.confirm_word.clear();
        }
    }
}

fn key_for(number: usize) -> egui::Key {
    match number {
        1 => egui::Key::Num1,
        2 => egui::Key::Num2,
        3 => egui::Key::Num3,
        4 => egui::Key::Num4,
        5 => egui::Key::Num5,
        6 => egui::Key::Num6,
        7 => egui::Key::Num7,
        8 => egui::Key::Num8,
        9 => egui::Key::Num9,
        _ => egui::Key::Num0,
    }
}

fn status_dot(ui: &mut egui::Ui, label: &str, ok: bool, word: &str) {
    let palette = theme::palette(ui.ctx());
    let colour = if ok { palette.ok } else { palette.text_4 };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.0, colour);
    ui.label(
        RichText::new(format!("{label} · {word}"))
            .size(9.5)
            .color(palette.text_3),
    );
}

fn rail_foot(ui: &mut egui::Ui, world: &World) {
    let palette = theme::palette(ui.ctx());
    egui::Panel::bottom("rail_foot")
        .exact_size(64.0)
        .frame(
            egui::Frame::new()
                .fill(palette.surface)
                .inner_margin(egui::Margin::symmetric(18, 12)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                icons::inline(ui, icons::Icon::Lock, 13.0, palette.ok);
                ui.label(
                    RichText::new("Dados só neste computador")
                        .size(theme::CAPTION)
                        .color(palette.text_3),
                );
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!("v{} · sem telemetria", world.version))
                    .size(theme::CAPTION)
                    .color(palette.text_4),
            );
        });
}

fn page_icon(page: Page) -> icons::Icon {
    match page {
        Page::Overview => icons::Icon::Dashboard,
        Page::Activity => icons::Icon::Activity,
        Page::Apps => icons::Icon::Apps,
        Page::Docker => icons::Icon::Container,
        Page::Documents => icons::Icon::Document,
        Page::Downloads => icons::Icon::Download,
        Page::Ai => icons::Icon::Spark,
        Page::Bibliography => icons::Icon::Book,
        Page::Network => icons::Icon::Network,
        Page::System => icons::Icon::Chip,
        Page::Tasks => icons::Icon::Checklist,
        Page::Mcp => icons::Icon::Plug,
        Page::Settings => icons::Icon::Sliders,
        Page::About => icons::Icon::Info,
    }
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
