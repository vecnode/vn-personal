//! Resumo and Atividade.

use egui::{RichText, Ui};

use vn_core::bytes::format_bytes;
use vn_core::output::LogEntry;
use vnp_core::apps::AppId;
use vnp_core::state::{DockerState, Load};

use crate::action::{Action, Page};
use crate::app::{Confirm, Window};
use crate::pages::app_state_pill;
use crate::theme;
use crate::widgets::{self, Kpi, Tone};
use crate::world::World;

/// The dashboard.
pub fn overview(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();

    if let DockerState::Down { reason } = &world.docker {
        widgets::accented_card(ui, Tone::Danger, |ui| {
            ui.horizontal(|ui| {
                widgets::severity(ui, "docker", Tone::Danger);
                ui.label(
                    RichText::new("Docker não está a responder")
                        .size(theme::BODY)
                        .strong(),
                );
            });
            widgets::caption(ui, reason);
            ui.add_space(6.0);
            if world.docker_starting {
                ui.horizontal(|ui| {
                    ui.spinner();
                    widgets::caption(ui, "A iniciar o Docker Desktop… o motor pode levar um minuto.");
                });
            } else if widgets::primary_button(ui, "Iniciar Docker").clicked() {
                window.confirm = Some(Confirm::StartDocker);
            }
        });
        ui.add_space(14.0);
    }

    if let DockerState::Denied { reason } = &world.docker {
        widgets::accented_card(ui, Tone::Warn, |ui| {
            ui.horizontal(|ui| {
                widgets::severity(ui, "docker", Tone::Warn);
                ui.label(
                    RichText::new("Docker está a correr, mas o acesso foi recusado")
                        .size(theme::BODY)
                        .strong(),
                );
            });
            widgets::caption(ui, reason);
            ui.add_space(6.0);
            if widgets::button(ui, "Tentar outra vez").clicked() {
                actions.push(Action::RefreshDocker);
            }
        });
        ui.add_space(14.0);
    }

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
                "A biblioteca, os scripts e os contextos de build vivem num repositório com \
                 scripts/ e docker/. Abre a aplicação a partir dessa pasta, ou define \
                 VN_PERSONAL_REPO_ROOT.",
            );
        });
        ui.add_space(14.0);
    }

    let (running, total) = match &world.docker {
        DockerState::Up { containers, .. } => (
            containers.iter().filter(|row| row.is_running()).count(),
            containers.len(),
        ),
        _ => (0, 0),
    };
    let images = match &world.docker {
        DockerState::Up { images, .. } => *images,
        _ => 0,
    };
    let (disk_free, disk_total) = match &world.system {
        Load::Ready(facts) => (facts.disk_available, facts.disk_total),
        _ => (0, 0),
    };
    let library = world.library.ready().map_or(0, |library| library.docs.len());
    let models = world.models().len();

    widgets::kpi_tiles(
        ui,
        &[
            Kpi {
                label: "Contentores",
                value: &format!("{running} / {total}"),
                text: false,
                support: Some("a correr"),
                foot: Some(&format!("{images} imagem(ns) no disco")),
            },
            Kpi {
                label: "Aplicações",
                value: &format!("{} / 6", world.apps_running()),
                text: false,
                support: Some("prontas a abrir"),
                foot: Some("Docker, 127.0.0.1"),
            },
            Kpi {
                label: "Modelos",
                value: &models.to_string(),
                text: false,
                support: Some("instalados"),
                foot: world.active_model(),
            },
            Kpi {
                label: "Documentos",
                value: &library.to_string(),
                text: false,
                support: Some("PDFs na biblioteca"),
                foot: world.paths.library.as_deref(),
            },
            Kpi {
                label: "Disco livre",
                value: &format_bytes(disk_free),
                text: false,
                support: Some("livres"),
                foot: Some(&format!("de {}", format_bytes(disk_total))),
            },
        ],
        5,
    );

    ui.add_space(18.0);
    widgets::section(ui, "Aplicações", None, None);
    ui.columns(3, |columns| {
        for (index, id) in AppId::ALL.into_iter().enumerate() {
            let column = &mut columns[index % 3];
            app_quick(column, world, id, &mut actions);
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

/// The overview's application cards are one size, so the second row starts on one line.
const QUICK_CARD_HEIGHT: f32 = 120.0;

fn app_quick(ui: &mut Ui, world: &World, id: AppId, actions: &mut Vec<Action>) {
    let state = world
        .app(id)
        .map_or(vnp_core::state::AppRunState::Unknown, |card| card.state);
    widgets::card(ui, |ui| {
        ui.set_min_height(QUICK_CARD_HEIGHT);
        ui.set_max_height(QUICK_CARD_HEIGHT);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(id.title())
                    .size(theme::BODY)
                    .strong()
                    .color(theme::palette(ui.ctx()).text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                app_state_pill(ui, state);
            });
        });
        // The sentence gets a fixed two-line window: a longer summary must not move the
        // buttons of one card below the buttons of the card beside it.
        ui.allocate_ui_with_layout(
            egui::Vec2::new(ui.available_width(), 34.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(id.summary())
                            .size(theme::CAPTION)
                            .color(theme::palette(ui.ctx()).text_3),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                if widgets::button(ui, "Abrir").clicked() {
                    actions.push(Action::OpenApp(id));
                }
                if matches!(
                    state,
                    vnp_core::state::AppRunState::Running | vnp_core::state::AppRunState::Ready
                ) && widgets::button(ui, "Parar").clicked()
                {
                    window_confirm_stop(actions, id);
                }
            });
        });
    });
}

fn window_confirm_stop(actions: &mut Vec<Action>, id: AppId) {
    actions.push(Action::StopApp(id));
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
            "A atividade aparece aqui à medida que abres aplicações, corres scripts ou falas com o modelo.",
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
        Some(Tag::Docker | Tag::Script | Tag::Net) => Some(palette.accent),
        Some(Tag::Mcp) => Some(palette.tool),
        Some(Tag::Ai) => Some(palette.accent_2),
        Some(Tag::Bib) => Some(palette.ok),
        None => None,
    };
    let (colour, prefix) = match entry {
        LogEntry::Command(_) => (palette.accent, "› "),
        LogEntry::Error(_) => (palette.danger, ""),
        // An MCP line arrived as an ordinary stream entry; its marker is what colours it,
        // even when the tool wrote it to standard error.
        LogEntry::Stderr(_) if tag(entry.text()) == Some(Tag::Mcp) => (palette.tool, ""),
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
