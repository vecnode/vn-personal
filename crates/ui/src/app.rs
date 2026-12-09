//! The window: the suite's chrome and vn-personal's pages.
//!
//! The top bar, the rail, the page header, the notice and the theme switch are
//! [`vn_shell::chrome::Chrome`]'s. This file supplies what the chrome needs from the
//! application — a badge count per page, the live status, the filter fields, the notice —
//! and draws the pages.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use egui::{RichText, Sense, Vec2};
use vn_shell::chrome::{Chrome, ShellEvent, View};
use vn_shell::logs::Logs;
use vn_shell::meta::AppMeta;
use vn_shell::prefs::WindowPrefs;

use vn_doc::{ConvertOptions, LinkColour, Paper, Template, TextAlign};
use vnp_core::settings::{AppConfig, Theme};

use crate::action::{Action, Page};
use crate::fonts;
use crate::look;
use crate::pages;
use crate::theme;
use crate::widgets;
use crate::world::World;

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
    /// Whether the Ollama panel is open on a window too narrow to show it inline.
    pub ollama_open: bool,
    /// The composer's height as measured last frame, so the transcript leaves room for it.
    pub ai_composer: f32,
    /// The model-download field.
    pub pull_input: String,
    /// The network target field.
    pub net_target: String,
    /// Whether the network page shows the raw scan output.
    pub net_raw: bool,
    /// The accounts the GitHub backup asks for.
    pub github_owners: String,
    /// Whether the activity page follows new lines.
    pub follow: bool,
    /// The configuration being edited on the settings page.
    pub settings: AppConfig,
    settings_loaded: bool,
    /// The reader's last uploaded page.
    pub reader_texture: Option<egui::TextureHandle>,
    /// The document, page and zoom the texture belongs to.
    pub reader_texture_key: Option<(String, usize, u32)>,
    /// Whether the reader shows the page's text beside the image.
    pub reader_text: bool,
    /// The Markdown file or folder to convert.
    pub docproc_input: String,
    /// The Markdown files the last drop brought in, in the order they arrived.
    pub docproc_dropped: Vec<String>,
    /// What the last drop refused, in one sentence.
    pub docproc_drop_note: Option<String>,
    /// The folder typed into the prompt Windows opens when it refuses the output folder.
    pub docproc_output: String,
    /// Which refused folder the prompt's field was filled for.
    pub docproc_prompt_for: Option<String>,
    /// The folder the git repositories are read from.
    pub git_root: String,
    /// The page template the converter uses.
    pub docproc_template: Template,
    /// The title the book opens on.
    pub docproc_title: String,
    /// The author the cover names.
    pub docproc_author: String,
    /// The paper size the converter uses.
    pub docproc_paper: Paper,
    /// The body size, in points.
    pub docproc_font: u8,
    /// The line height, as a percentage of the body size.
    pub docproc_leading: u16,
    /// The margin, in millimetres.
    pub docproc_margin: u16,
    /// How the body is set on the page.
    pub docproc_align: TextAlign,
    /// The space between two list items, in points.
    pub docproc_item_gap: u16,
    /// The space after a paragraph, in points.
    pub docproc_paragraph_gap: u16,
    /// The space before a heading, in points.
    pub docproc_heading_before: u16,
    /// Whether links print black.
    pub docproc_black_links: bool,
    /// Whether the PDF draws a page number in the footer.
    pub docproc_page_numbers: bool,
    /// Whether the footer reads «3 de 12».
    pub docproc_page_total: bool,
    /// Whether every body page carries the running header.
    pub docproc_header: bool,
    /// Whether a link in the Markdown is clickable in the PDF.
    pub docproc_clickable_links: bool,
    /// Whether the cover is drawn.
    pub docproc_cover: bool,
    /// Whether the contents page is drawn.
    pub docproc_contents: bool,
    /// Whether sections are numbered.
    pub docproc_numbered: bool,
    /// Whether every section starts on a new page.
    pub docproc_section_break: bool,
    /// The folder the PDFs go in; empty is `output/` beside the executable.
    pub docproc_output_dir: String,
    /// Open the output folder when the conversion finishes.
    pub docproc_open_after: bool,
    /// Whether the PDF preview modal is open.
    pub docproc_preview: bool,
    /// Whether the template's own knobs are showing.
    pub docproc_editor: bool,
    /// Which page of the preview is showing.
    pub docproc_preview_page: usize,
    /// The preview's pages, and a fingerprint of the options they were laid out from.
    docproc_pages: Option<(u64, Vec<vn_doc::layout::Page>)>,
    /// The link the downloader will fetch.
    pub download_url: String,
    /// Which HLS variant the inspector's list has selected.
    pub download_variant: Option<usize>,
    /// Open the finished download with the system handler.
    pub download_open_after: bool,
    /// Whether the downloader's rules are open in a modal.
    pub download_info: bool,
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
        let doc = world.settings.doc.to_options();
        Self {
            page,
            dark,
            chrome: None,
            logs,
            output_filter: String::new(),
            library_filter: String::new(),
            chat_input: String::new(),
            ollama_open: false,
            ai_composer: 0.0,
            pull_input: String::new(),
            net_target: String::new(),
            net_raw: false,
            github_owners: String::new(),
            follow: true,
            settings: world.settings.clone(),
            settings_loaded: true,
            reader_texture: None,
            reader_texture_key: None,
            reader_text: false,
            docproc_input: String::new(),
            docproc_dropped: Vec::new(),
            docproc_drop_note: None,
            docproc_output: String::new(),
            docproc_prompt_for: None,
            git_root: world.settings.git.root.clone(),
            docproc_template: doc.template,
            docproc_title: doc.title.clone(),
            docproc_author: doc.author.clone(),
            docproc_paper: doc.paper,
            docproc_font: doc.font_size,
            docproc_leading: doc.leading_percent,
            docproc_margin: doc.margin_mm,
            docproc_align: doc.align,
            docproc_item_gap: doc.item_gap_pt,
            docproc_paragraph_gap: doc.paragraph_gap_pt,
            docproc_heading_before: doc.heading_before_pt,
            docproc_black_links: doc.link_colour == LinkColour::Black,
            docproc_page_numbers: doc.page_numbers,
            docproc_page_total: doc.page_number_total,
            docproc_header: doc.running_header,
            docproc_clickable_links: doc.clickable_links,
            docproc_cover: doc.flow.cover,
            docproc_contents: doc.flow.contents,
            docproc_numbered: doc.flow.numbered_sections,
            docproc_section_break: doc.flow.section_break,
            docproc_output_dir: String::new(),
            docproc_open_after: doc.open_after,
            docproc_preview: false,
            docproc_editor: true,
            docproc_preview_page: 0,
            docproc_pages: None,
            download_url: String::new(),
            download_variant: None,
            download_open_after: false,
            download_info: false,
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
        // The git folder is typed on the System page. A save from anywhere else (a theme
        // switch, say) must not overwrite a path that is half-written there, so the field
        // follows the file only while it is empty or still holding the saved value.
        let previous_git = self.settings.git.root.clone();
        if self.git_root.trim().is_empty() || self.git_root == previous_git {
            self.git_root = config.git.root.clone();
        }
        self.settings = config.clone();
        self.settings_loaded = true;
        // A conversion saves what it used, and the save reaches the window as the
        // configuration it wrote: the chips follow it so the next conversion starts where
        // this one ended instead of on the values the window opened with.
        let doc = config.doc.to_options();
        self.docproc_template = doc.template;
        self.docproc_title = doc.title.clone();
        self.docproc_author = doc.author.clone();
        self.docproc_paper = doc.paper;
        self.docproc_font = doc.font_size;
        self.docproc_leading = doc.leading_percent;
        self.docproc_margin = doc.margin_mm;
        self.docproc_align = doc.align;
        self.docproc_item_gap = doc.item_gap_pt;
        self.docproc_paragraph_gap = doc.paragraph_gap_pt;
        self.docproc_heading_before = doc.heading_before_pt;
        self.docproc_black_links = doc.link_colour == LinkColour::Black;
        self.docproc_page_numbers = doc.page_numbers;
        self.docproc_page_total = doc.page_number_total;
        self.docproc_header = doc.running_header;
        self.docproc_clickable_links = doc.clickable_links;
        self.docproc_cover = doc.flow.cover;
        self.docproc_contents = doc.flow.contents;
        self.docproc_numbered = doc.flow.numbered_sections;
        self.docproc_section_break = doc.flow.section_break;
        self.docproc_open_after = doc.open_after;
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

    /// The conversion the page currently describes.
    #[must_use]
    pub fn docproc_options(&self) -> ConvertOptions {
        let mut options = ConvertOptions::for_template(self.docproc_template);
        options.flow.cover = self.docproc_cover;
        options.flow.contents = self.docproc_contents;
        options.flow.numbered_sections = self.docproc_numbered;
        options.flow.section_break = self.docproc_section_break;
        options.paper = self.docproc_paper;
        options.font_size = self.docproc_font;
        options.leading_percent = self.docproc_leading;
        options.margin_mm = self.docproc_margin;
        options.align = self.docproc_align;
        options.item_gap_pt = self.docproc_item_gap;
        options.paragraph_gap_pt = self.docproc_paragraph_gap;
        options.heading_before_pt = self.docproc_heading_before;
        options.link_colour = if self.docproc_black_links {
            LinkColour::Black
        } else {
            LinkColour::Blue
        };
        options.page_numbers = self.docproc_page_numbers;
        options.page_number_total = self.docproc_page_total;
        options.running_header = self.docproc_header;
        options.clickable_links = self.docproc_clickable_links;
        options.title = self.docproc_title.clone();
        options.author = self.docproc_author.clone();
        options.open_after = self.docproc_open_after;
        options
    }

    /// The pages the preview draws.
    ///
    /// Laid out once per change of the conversion rather than once per frame: the options
    /// hash is the key, so every control on the page invalidates it by existing, and no
    /// field can be forgotten here when another one is added.
    pub fn preview_pages(&mut self, ctx: &egui::Context) -> &[vn_doc::layout::Page] {
        let options = self.docproc_options();
        let mut hasher = DefaultHasher::new();
        options.hash(&mut hasher);
        let key = hasher.finish();
        if self.docproc_pages.as_ref().map(|(cached, _)| *cached) != Some(key) {
            self.docproc_pages = Some((key, crate::preview::pages(ctx, &options)));
        }
        self.docproc_pages
            .as_ref()
            .map_or(&[], |(_, pages)| pages.as_slice())
    }

    /// Draw one frame and return what the person asked for.
    pub fn show(&mut self, root: &mut egui::Ui, world: &World) -> Vec<Action> {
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
        // The header and the page both decide about the Ollama panel, and only one of them
        // can borrow the window: the header writes a cell and the page adopts it below.
        let ollama_open = std::cell::Cell::new(self.ollama_open);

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
            Page::Ai => {
                // The panel is inline when there is room for it; on a narrow window this is
                // its only door, so the header carries it.
                let content = ui.ctx().content_rect().width()
                    - look::BRAND.geometry.sidebar_width
                    - 2.0 * look::BRAND.geometry.content_margin;
                if !pages::ollama::panel_inline(content)
                    && widgets::button_with(
                        ui,
                        widgets::ButtonKind::Secondary,
                        Some(crate::icons::Icon::Sliders),
                        "Ollama",
                        true,
                    )
                    .clicked()
                {
                    ollama_open.set(!ollama_open.get());
                }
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
                self.ollama_open = ollama_open.get();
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

        self.chrome = Some(chrome);
        actions
    }

    /// How many things a page holds, for the rail badge.
    fn count_for(&self, page: Page, world: &World) -> Option<usize> {
        match page {
            Page::Documents => world.library.ready().map(|library| library.docs.len()),
            Page::Ai => world.ai.status.is_up().then(|| world.models().len()),
            Page::Activity => (world.output.unread > 0).then_some(world.output.unread),
            _ => None,
        }
    }
}

/// Ollama, as the top bar reports it.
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
        frame_world(page, records, &World::default())
    }

    /// The same frame, over a `World` a test built to show a state the pages must draw.
    fn frame_world(page: Page, records: &[vn_core::log::Record], world: &World) -> (usize, String) {
        let context = egui::Context::default();
        let mut window = Window::new(&context, world, Logs::new(None));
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
                let _ = window.show(ui, world);
            });
            output.textures_delta.clear();
            shapes = output.shapes.len();
            text = text_of(&output.shapes);
        }
        (shapes, text)
    }

    /// The same frame at a window size a page's own layout depends on.
    fn frame_sized(page: Page, world: &World, size: [f32; 2]) -> (usize, String) {
        let context = egui::Context::default();
        let mut window = Window::new(&context, world, Logs::new(None));
        window.set_page(page);
        let mut shapes = 0;
        let mut text = String::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(size[0], size[1]),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                let _ = window.show(ui, world);
            });
            output.textures_delta.clear();
            shapes = output.shapes.len();
            text = text_of(&output.shapes);
        }
        (shapes, text)
    }

    /// A world whose endpoint answered with one tool-capable model.
    fn a_ready_world() -> World {
        use vnp_core::state::{AiStatus, ModelInfo};
        let mut world = World::default();
        world.ai.status = AiStatus::Ready {
            host: "http://127.0.0.1:11434".to_owned(),
            models: vec![ModelInfo {
                name: "glm-4.7-flash:latest".to_owned(),
                tools: true,
            }],
        };
        world.settings.ollama.host = "http://127.0.0.1:11434".to_owned();
        world
    }

    #[test]
    fn the_ai_page_draws_the_conversation_and_its_tools() {
        // The page is a conversation: the person's question, the model's answer with the
        // tool it called and when, and the composer under both. The model's name has to
        // come from the turn itself, not from whatever is selected now.
        use vnp_core::state::{ChatRole, ChatTurn};
        let mut world = a_ready_world();
        world.ai.selected = Some("glm-4.7-flash:latest".to_owned());
        world.ai.chat.apply(vnp_chat::Delta::Tokens(1234));
        world.ai.chat.push(ChatTurn {
            role: ChatRole::User,
            model: None,
            thinking: None,
            text: "O que está a correr?".to_owned(),
            tools: Vec::new(),
            at: "2026-12-09T17:21:00Z".to_owned(),
        });
        world.ai.chat.push(ChatTurn {
            role: ChatRole::Assistant,
            model: Some("gpt-oss:20b".to_owned()),
            thinking: Some("Vejo os processos acima de 500 MB.".to_owned()),
            text: "Três processos acima de 500 MB.".to_owned(),
            tools: vec!["sistema.processos · 14 processos".to_owned()],
            at: "2026-12-09T17:21:40Z".to_owned(),
        });
        let (_, text) = frame_sized(Page::Ai, &world, [1400.0, 900.0]);
        for expected in [
            "O que está a correr?",
            "Três processos acima de 500 MB.",
            "sistema.processos · 14 processos",
            "gpt-oss:20b",
            "17:21",
            "com ferramentas",
            "Pergunta o que está a correr",
            "Só os modelos com ferramentas",
            "1 turno · 1 234 tokens",
        ] {
            assert!(
                text.contains(expected),
                "the conversation did not draw {expected:?}:\n{text}"
            );
        }
    }

    #[test]
    fn the_ai_page_folds_its_panel_into_the_header_on_a_narrow_window() {
        // Under the threshold the panel would leave the transcript unreadable, so it moves
        // behind the header's button. The panel's own sentence is the tell.
        let world = a_ready_world();
        let (_, text) = frame_sized(Page::Ai, &world, [980.0, 760.0]);
        assert!(
            !text.contains("Só os modelos com ferramentas"),
            "the panel drew inline on a narrow window:\n{text}"
        );
        assert!(
            text.lines().any(|line| line.trim() == "Ollama"),
            "the header did not offer the panel's door:\n{text}"
        );
        assert!(
            text.contains("Pergunta o que está a correr"),
            "the composer did not survive the fold:\n{text}"
        );
    }

    #[test]
    fn the_folded_panel_opens_as_a_window_with_the_same_facts() {
        // The header's button is the only door to the panel on a narrow window; opening it
        // has to show the endpoint, the models and the download field, not an empty shell.
        let world = a_ready_world();
        let context = egui::Context::default();
        let mut window = Window::new(&context, &world, Logs::new(None));
        window.set_page(Page::Ai);
        window.ollama_open = true;
        let mut text = String::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(980.0, 760.0),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                let _ = window.show(ui, &world);
            });
            output.textures_delta.clear();
            text = text_of(&output.shapes);
        }
        for expected in [
            "Só os modelos com ferramentas",
            "glm-4.7-flash:latest",
            "Descarregar",
            "127.0.0.1:11434",
        ] {
            assert!(
                text.contains(expected),
                "the panel window did not draw {expected:?}:\n{text}"
            );
        }
    }

    #[test]
    fn the_ai_page_writes_the_answer_as_it_arrives() {
        // A streamed turn is drawn where the finished one will be: what the model is
        // thinking, the tool it asked for, and the sentence so far.
        let mut world = a_ready_world();
        world.ai.selected = Some("glm-4.7-flash:latest".to_owned());
        world.ai.busy = true;
        world
            .ai
            .chat
            .apply(vnp_chat::Delta::Started("glm-4.7-flash:latest".to_owned()));
        world.ai.chat.apply(vnp_chat::Delta::Thinking(
            "Vou verificar o que está a correr.".to_owned(),
        ));
        world
            .ai
            .chat
            .apply(vnp_chat::Delta::Content("Encontrei três processos".to_owned()));
        world.ai.chat.apply(vnp_chat::Delta::Tool(
            "sistema.processos({\"todos\":true})".to_owned(),
        ));
        let (_, text) = frame_sized(Page::Ai, &world, [1400.0, 900.0]);
        for expected in [
            "a escrever",
            "A PENSAR",
            "Vou verificar o que está a correr.",
            "sistema.processos({\"todos\":true})",
            "Encontrei três processos",
        ] {
            assert!(
                text.contains(expected),
                "the stream did not draw {expected:?}:\n{text}"
            );
        }
    }

    #[test]
    fn the_ai_page_says_why_it_cannot_reach_ollama() {
        use vnp_core::state::AiStatus;
        let mut world = World::default();
        world.ai.status = AiStatus::Off {
            reason: "connection refused".to_owned(),
        };
        let (_, text) = frame_sized(Page::Ai, &world, [1400.0, 900.0]);
        for expected in [
            "O Ollama não está a responder",
            "connection refused",
            "Tentar outra vez",
        ] {
            assert!(
                text.contains(expected),
                "the page did not say {expected:?}:\n{text}"
            );
        }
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

    #[test]
    fn the_process_page_opens_on_a_drop_target() {
        // The drop target is the page's first element: a person dragging a Markdown file
        // onto the window has to see where it will land before they let go.
        let (_, text) = frame(Page::Process, &[]);
        assert!(text.contains("larga ficheiros"), "{text}");
        assert!(text.contains(".md"), "{text}");
        assert!(text.contains("Converter"), "{text}");
    }

    #[test]
    fn the_system_page_offers_the_git_folder() {
        // The git root is a preference, not a constant: the page has to show the field and
        // the default it falls back to. A micro-label is drawn in capitals, so the check
        // folds the case rather than depending on it.
        let (_, text) = frame(Page::System, &[]);
        let text = text.to_lowercase();
        assert!(text.contains("pasta dos repositórios"), "{text}");
        assert!(text.contains("~/dev"), "{text}");
        assert!(text.contains("usar esta pasta"), "{text}");
        assert!(text.contains("predefinido"), "{text}");
    }

    #[test]
    fn a_converted_document_offers_to_open_each_pdf() {
        // The output folder is the point of the page; a person who converted a document
        // has to be able to open it from here, not go looking for it.
        let world = World {
            docproc: vnp_core::state::Load::Ready(vnp_core::docproc::ConvertReport {
                folder: "C:\\app\\output\\pdf-2026".to_owned(),
                files: vec![vnp_core::docproc::ConvertedFile {
                    source: "C:\\docs\\note.md".to_owned(),
                    output: "C:\\app\\output\\pdf-2026\\note.pdf".to_owned(),
                    pages: 1,
                }],
                warnings: 0,
            }),
            ..World::default()
        };
        let (_, text) = frame_world(Page::Process, &[], &world);
        let text = text.to_lowercase();
        for expected in ["note.pdf", "abrir pasta"] {
            assert!(
                text.contains(expected),
                "the result did not offer {expected:?}:\n{text}"
            );
        }
    }

    #[test]
    fn a_refused_folder_opens_a_modal_with_a_place_to_save() {
        // Windows can refuse the Desktop this process runs from (a lowered-integrity
        // window is the common case). The page has to say what was refused and ask where
        // the PDFs go, instead of ending in an error with nothing to do next.
        let world = World {
            docproc_prompt: Some(vnp_core::docproc::FolderPrompt {
                sources: vec!["C:\\docs\\portfolio.md".to_owned()],
                options: vn_doc::ConvertOptions::default(),
                refused: "C:\\Users\\ana\\Desktop".to_owned(),
                default: "C:\\Users\\ana\\Desktop".to_owned(),
                reason: "Access is denied. (os error 5)".to_owned(),
                suggested: vec!["C:\\Users\\ana\\AppData\\Local\\Temp\\vn-personal-pdf".to_owned()],
            }),
            ..World::default()
        };
        let (_, text) = frame_world(Page::Process, &[], &world);
        let text = text.to_lowercase();
        for expected in [
            "o windows recusou a pasta dos pdfs",
            "access is denied",
            "escolher a pasta dos pdfs",
            "guardar aqui",
            "cancelar",
            "vn-personal-pdf",
        ] {
            assert!(
                text.contains(expected),
                "the prompt did not draw {expected:?}:\n{text}"
            );
        }
    }

    #[test]
    fn the_network_page_draws_the_report_it_was_given() {
        use vnp_core::net::{Adapter, Connectivity, DnsAnswer, Probe};
        let mut world = World::default();
        world.net.internet = Some(Connectivity {
            adapters: vec![Adapter {
                name: "Ethernet".to_owned(),
                addresses: vec!["192.168.1.92".to_owned(), "fe80::1".to_owned()],
                up: true,
                mtu: 1500,
                mac: "aa:bb:cc:dd:ee:ff".to_owned(),
                received: 539 * 1024 * 1024,
                transmitted: 1_500_000_000,
            }],
            dns: Some(DnsAnswer {
                host: "www.microsoft.com".to_owned(),
                addresses: vec!["20.76.201.171".to_owned()],
                milliseconds: 23,
            }),
            probes: vec![Probe {
                target: "1.1.1.1:443".to_owned(),
                ok: true,
                milliseconds: 19,
            }],
            received: 565 * 1024 * 1024,
            transmitted: 1_600_000_000,
            packets_received: 1_200_000,
            packets_transmitted: 900_000,
            errors: 0,
            elapsed_ms: 1_812,
        });
        let (_, text) = frame_world(Page::Network, &[], &world);
        let text = text.to_lowercase();
        for expected in [
            "ligado à internet",
            "alcance",
            "1.1.1.1:443",
            "19 ms",
            "www.microsoft.com",
            "ethernet",
            "192.168.1.92",
            "1500",
            "tráfego",
            "pacotes",
            "copiar relatório",
        ] {
            assert!(
                text.contains(expected),
                "the report did not draw {expected:?}:\n{text}"
            );
        }
    }
}
