//! Resumo and Atividade.

use egui::{RichText, Ui};

use vn_core::bytes::format_bytes;
use vn_core::output::LogEntry;
use vnp_core::state::Load;

use crate::action::{Action, Page};
use crate::app::Window;
use crate::theme;
use crate::widgets::{self, Kpi, Tone};
use crate::world::World;

/// The dashboard.
pub fn overview(_window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();

    if let Some(error) = &world.error {
        widgets::accented_card(ui, Tone::Warn, |ui| {
            ui.horizontal(|ui| {
                widgets::severity(ui, "config", Tone::Warn);
                ui.label(
                    RichText::new("A configuração precisou de atenção")
                        .size(theme::BODY)
                        .strong(),
                );
            });
            widgets::caption(ui, error);
        });
        ui.add_space(14.0);
    }

    if world.paths.repo.is_none() {
        widgets::accented_card(ui, Tone::Warn, |ui| {
            ui.label(
                RichText::new("Não encontrei o repositório")
                    .size(theme::BODY)
                    .strong(),
            );
            widgets::caption(
                ui,
                "A biblioteca e os scripts vivem num repositório com scripts/ e library/. \
                 Abre a aplicação a partir dessa pasta, ou define VN_PERSONAL_REPO_ROOT.",
            );
        });
        ui.add_space(14.0);
    }

    let (disk_free, disk_total) = match &world.system {
        Load::Ready(facts) => (facts.disk_available, facts.disk_total),
        _ => (0, 0),
    };
    let library = world.library.ready().map_or(0, |library| library.docs.len());
    let downloads = world
        .downloads
        .ready()
        .map_or(0, |downloads| downloads.files.len());
    let models = world.models().len();

    widgets::kpi_tiles(
        ui,
        &[
            Kpi {
                label: "Documentos",
                value: &library.to_string(),
                text: false,
                support: Some("PDFs na biblioteca"),
                foot: world.paths.library.as_deref(),
            },
            Kpi {
                label: "Transferências",
                value: &downloads.to_string(),
                text: false,
                support: Some("ficheiros no Desktop"),
                foot: Some(world.paths.desktop.as_str()),
            },
            Kpi {
                label: "Modelos",
                value: &models.to_string(),
                text: false,
                support: Some("instalados"),
                foot: world.active_model(),
            },
            Kpi {
                label: "Disco livre",
                value: &format_bytes(disk_free),
                text: false,
                support: Some("livres"),
                foot: Some(&format!("de {}", format_bytes(disk_total))),
            },
        ],
        4,
    );

    ui.add_space(18.0);
    widgets::section(ui, "Atalhos", None, None);
    ui.columns(4, |columns| {
        for (index, (title, summary, page)) in [
            (
                "Documentos",
                "Lê um PDF da biblioteca dentro da janela.",
                Page::Documents,
            ),
            (
                "Transferências",
                "Cola um link e guarda o vídeo no Desktop.",
                Page::Downloads,
            ),
            (
                "Processar",
                "Transforma Markdown em PDF, sem pandoc.",
                Page::Process,
            ),
            ("IA", "Fala com o Ollama desta máquina.", Page::Ai),
        ]
        .into_iter()
        .enumerate()
        {
            let column = &mut columns[index % 4];
            quick_card(column, title, summary, page, &mut actions);
            column.add_space(8.0);
        }
    });

    ui.add_space(16.0);
    widgets::section(ui, "Atividade recente", None, None);
    widgets::card(ui, |ui| {
        let entries: Vec<&LogEntry> = world.output.entries.iter().rev().take(8).collect();
        if entries.is_empty() {
            widgets::caption(ui, "Ainda não há nada nesta sessão.");
        } else {
            for entry in entries.into_iter().rev() {
                entry_line(ui, entry);
            }
        }
        ui.add_space(6.0);
        if widgets::chip(ui, false, "ver tudo").clicked() {
            actions.push(Action::SetPage(Page::Activity));
        }
    });

    ui.add_space(12.0);
    widgets::footnote(ui, "Dados só neste computador · sem telemetria · sem servidores");
    actions
}

/// One shortcut card, one size so the row stays level.
const QUICK_CARD_HEIGHT: f32 = 108.0;

fn quick_card(ui: &mut Ui, title: &str, summary: &str, page: Page, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        ui.set_min_height(QUICK_CARD_HEIGHT);
        ui.set_max_height(QUICK_CARD_HEIGHT);
        ui.label(
            RichText::new(title)
                .size(theme::BODY)
                .strong()
                .color(theme::palette(ui.ctx()).text),
        );
        ui.allocate_ui_with_layout(
            egui::Vec2::new(ui.available_width(), 34.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(summary)
                            .size(theme::CAPTION)
                            .color(theme::palette(ui.ctx()).text_3),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            if widgets::button(ui, "Abrir").clicked() {
                actions.push(Action::SetPage(page));
            }
        });
    });
}

/// The full activity log.
pub fn activity(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        if widgets::chip(ui, window.follow, "seguir").clicked() {
            window.follow = !window.follow;
        }
        if widgets::chip(ui, false, "limpar").clicked() {
            actions.push(Action::ClearOutput);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::caption(
                ui,
                &format!(
                    "{} linha(s) em memória · {}{}logs{}vn-personal.log",
                    world.output.entries.len(),
                    world.paths.data,
                    std::path::MAIN_SEPARATOR,
                    std::path::MAIN_SEPARATOR
                ),
            );
        });
    });
    ui.add_space(10.0);

    let visible = world.output.visible();
    if visible.is_empty() {
        widgets::empty(
            ui,
            "Nada para mostrar",
            "A atividade aparece aqui à medida que abres documentos, descarregas ficheiros ou falas com o modelo.",
        );
        return actions;
    }
    let start = visible.len().saturating_sub(500);
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for entry in &visible[start..] {
            entry_line(ui, entry);
        }
    });
    ui.add_space(8.0);
    widgets::footnote(
        ui,
        &format!(
            "São mostradas as últimas {} de {} linhas; o ficheiro de log guarda tudo.",
            visible.len() - start,
            visible.len()
        ),
    );
    actions
}

/// One activity line, coloured by what it is.
pub(crate) fn entry_line(ui: &mut Ui, entry: &LogEntry) {
    use vnp_core::tag::{Tag, tag};
    let palette = theme::palette(ui.ctx());
    let tag_colour = match tag(entry.text()) {
        Some(Tag::Script | Tag::Net) => Some(palette.accent),
        Some(Tag::Ai) => Some(palette.accent_2),
        Some(Tag::Bib) => Some(palette.ok),
        None => None,
    };
    let (colour, prefix) = match entry {
        LogEntry::Command(_) => (palette.accent, "› "),
        LogEntry::Error(_) => (palette.danger, ""),
        LogEntry::Stderr(_) => (palette.warn, ""),
        LogEntry::Info(_) | LogEntry::Stdout(_) => (tag_colour.unwrap_or(palette.text_2), ""),
    };
    let text = format!("{prefix}{}", entry.text());
    let mut rich = RichText::new(text).size(theme::MONO).monospace().color(colour);
    if matches!(entry, LogEntry::Command(_)) {
        rich = rich.strong();
    }
    ui.add(egui::Label::new(rich).wrap());
}
