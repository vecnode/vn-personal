//! Aplicações, Docker, Documentos and Transferências.

use std::path::Path;

use egui::{RichText, Ui};

use vn_core::bytes::format_bytes;
use vnp_core::apps::AppId;
use vnp_core::docproc::{ConvertOptions, LinkColour, Paper};
use vnp_core::state::{AppRunState, DockerState, LibraryState, Load};

use crate::action::Action;
use crate::app::{Confirm, Window};
use crate::pages::app_state_pill;
use crate::theme;
use crate::widgets::{self, Column, Tone};
use crate::world::World;

/// The three applications.
pub fn applications(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    if let DockerState::Down { reason } = &world.docker {
        widgets::accented_card(ui, Tone::Warn, |ui| {
            ui.label(
                RichText::new("Docker não está a responder")
                    .size(theme::BODY)
                    .strong(),
            );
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
        ui.add_space(12.0);
    }
    if let DockerState::Denied { reason } = &world.docker {
        widgets::accented_card(ui, Tone::Warn, |ui| {
            ui.label(
                RichText::new("Docker está a correr, mas o acesso foi recusado")
                    .size(theme::BODY)
                    .strong(),
            );
            widgets::caption(ui, reason);
            ui.add_space(6.0);
            if widgets::button(ui, "Tentar outra vez").clicked() {
                actions.push(Action::RefreshDocker);
            }
        });
        ui.add_space(12.0);
    }
    widgets::footnote(
        ui,
        "Cada aplicação publica a sua porta em 127.0.0.1, corre sem privilégios e é parada com \
         `docker stop`. Os dados ficam nas tuas pastas, nunca na imagem.",
    );
    ui.add_space(12.0);
    ui.columns(2, |columns| {
        for (index, id) in AppId::ALL.into_iter().enumerate() {
            let column = &mut columns[index % 2];
            application_card(window, column, world, id, &mut actions);
            column.add_space(10.0);
        }
    });
    actions
}

/// Every application card is one size, so a two-line summary cannot shift the next row.
const APPLICATION_CARD_HEIGHT: f32 = 124.0;

fn application_card(window: &mut Window, ui: &mut Ui, world: &World, id: AppId, actions: &mut Vec<Action>) {
    let palette = theme::palette(ui.ctx());
    let state = world.app(id).map_or(AppRunState::Unknown, |card| card.state);
    widgets::card(ui, |ui| {
        ui.set_min_height(APPLICATION_CARD_HEIGHT);
        ui.set_max_height(APPLICATION_CARD_HEIGHT);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(id.title())
                    .size(theme::BODY)
                    .strong()
                    .color(palette.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                app_state_pill(ui, state);
            });
        });
        // Two lines of summary are reserved whatever the sentence is; the buttons below
        // sit on one line because the text above cannot grow into their space.
        ui.allocate_ui_with_layout(
            egui::Vec2::new(ui.available_width(), 34.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(id.summary())
                            .size(theme::CAPTION)
                            .color(palette.text_3),
                    )
                    .wrap(),
                );
            },
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("localhost:{}", id.port()))
                    .size(theme::MONO)
                    .monospace()
                    .color(palette.text_2),
            );
            widgets::badge(
                ui,
                if id.builds_locally() { "build" } else { "pull" },
                Tone::Slate,
            );
            widgets::badge(ui, if id.recreates() { "recreate" } else { "reuse" }, Tone::Slate);
        });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let enabled = !matches!(state, AppRunState::Unknown | AppRunState::Building);
                if widgets::primary_button_enabled(ui, "Abrir", enabled).clicked() {
                    actions.push(Action::OpenApp(id));
                }
                if matches!(state, AppRunState::Running | AppRunState::Ready)
                    && widgets::button(ui, "Parar").clicked()
                {
                    window.confirm = Some(Confirm::StopApp(id));
                }
                if matches!(
                    state,
                    AppRunState::Running | AppRunState::Ready | AppRunState::Stopped
                ) && widgets::button(ui, "Reiniciar").clicked()
                {
                    window.confirm = Some(Confirm::RestartApp(id));
                }
                if widgets::button(ui, "Logs").clicked() {
                    window.logs_for = Some(id.container_name().to_owned());
                    actions.push(Action::DockerLogs(id.container_name().to_owned()));
                }
            });
        });
    });
}

/// Docker itself.
pub fn docker(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    match &world.docker {
        DockerState::Unknown => {
            widgets::caption(ui, "A perguntar ao Docker…");
        }
        DockerState::Down { reason } => {
            widgets::accented_card(ui, Tone::Danger, |ui| {
                ui.label(RichText::new("O daemon não responde").size(theme::BODY).strong());
                widgets::caption(ui, reason);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if world.docker_starting {
                        ui.spinner();
                        widgets::caption(ui, "A iniciar o Docker Desktop…");
                    } else if widgets::primary_button(ui, "Iniciar Docker").clicked() {
                        window.confirm = Some(Confirm::StartDocker);
                    }
                    if widgets::button(ui, "Tentar outra vez").clicked() {
                        actions.push(Action::RefreshDocker);
                    }
                });
            });
        }
        DockerState::Denied { reason } => {
            widgets::accented_card(ui, Tone::Warn, |ui| {
                ui.label(
                    RichText::new("Acesso ao Docker recusado")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if widgets::button(ui, "Tentar outra vez").clicked() {
                        actions.push(Action::RefreshDocker);
                    }
                });
            });
        }
        DockerState::Up {
            containers,
            images,
            disk,
        } => {
            let running = containers.iter().filter(|row| row.is_running()).count();
            widgets::kpi_tiles(
                ui,
                &[
                    widgets::Kpi {
                        label: "A correr",
                        value: &running.to_string(),
                        text: false,
                        support: Some("contentores neste momento"),
                        foot: None,
                    },
                    widgets::Kpi {
                        label: "Total",
                        value: &containers.len().to_string(),
                        text: false,
                        support: Some("contentores que o Docker conhece"),
                        foot: None,
                    },
                    widgets::Kpi {
                        label: "Imagens",
                        value: &images.to_string(),
                        text: false,
                        support: Some("no disco local"),
                        foot: None,
                    },
                ],
                3,
            );
            ui.add_space(14.0);

            let columns = [
                Column::new("Contentor"),
                Column::new("Imagem").optional(),
                Column::at("Estado", 100.0),
                Column::at("Portas", 150.0).optional(),
                Column::at("", 150.0),
            ];
            widgets::table(
                ui,
                &columns,
                containers,
                |row| row.is_running(),
                |cells, row| {
                    cells.strong(&row.name);
                    cells.muted(&row.image);
                    cells.pill(&row.state, if row.is_running() { Tone::Ok } else { Tone::Slate });
                    cells.mono(&row.ports);
                    cells.custom(|ui| {
                        ui.horizontal(|ui| {
                            if row.is_running() {
                                if widgets::chip(ui, false, "parar").clicked() {
                                    actions.push(Action::DockerStop(row.name.clone()));
                                }
                            } else if widgets::chip(ui, false, "iniciar").clicked() {
                                actions.push(Action::DockerStart(row.name.clone()));
                            }
                            if widgets::chip(ui, false, "logs").clicked() {
                                window.logs_for = Some(row.name.clone());
                                actions.push(Action::DockerLogs(row.name.clone()));
                            }
                        });
                    });
                },
            );

            ui.add_space(16.0);
            widgets::section(
                ui,
                "Manutenção",
                None,
                Some("Estas ações são do Docker inteiro, não só das aplicações desta janela."),
            );
            ui.horizontal_wrapped(|ui| {
                if widgets::button(ui, "Atualizar").clicked() {
                    actions.push(Action::RefreshDocker);
                }
                if widgets::button(ui, "Prune").clicked() {
                    window.confirm = Some(Confirm::DockerPrune);
                }
                if widgets::button(ui, "Parar todos").clicked() {
                    window.confirm = Some(Confirm::DockerStopAll);
                }
                if widgets::button(ui, "Remover contentores").clicked() {
                    window.confirm = Some(Confirm::DockerRemoveContainers);
                }
                if widgets::button(ui, "Remover imagens").clicked() {
                    window.confirm = Some(Confirm::DockerRemoveImages);
                }
            });

            if let Some(disk) = disk {
                ui.add_space(14.0);
                widgets::card(ui, |ui| {
                    widgets::micro_label(ui, "Espaço", theme::palette(ui.ctx()).text_4);
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(disk)
                                .size(theme::MONO)
                                .monospace()
                                .color(theme::palette(ui.ctx()).text_2),
                        )
                        .selectable(true),
                    );
                });
            }
        }
    }
    actions
}

/// The library.
pub fn documents(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    match &world.reader.doc {
        Load::Loading => {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    widgets::caption(ui, "A abrir o documento…");
                });
            });
            return Vec::new();
        }
        Load::Failed(reason) => {
            let mut actions = Vec::new();
            widgets::accented_card(ui, Tone::Danger, |ui| {
                ui.label(
                    RichText::new("O documento não pôde ser aberto")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
                ui.add_space(6.0);
                if widgets::button(ui, "Voltar à biblioteca").clicked() {
                    actions.push(Action::ReaderClose);
                }
            });
            return actions;
        }
        Load::Ready(doc) => return reader(window, ui, world, doc),
        Load::Unknown => {}
    }
    let mut actions = Vec::new();
    match &world.library {
        Load::Unknown | Load::Loading => {
            widgets::caption(ui, "A ler a biblioteca…");
            return actions;
        }
        Load::Failed(reason) => {
            widgets::accented_card(ui, Tone::Danger, |ui| {
                ui.label(
                    RichText::new("A biblioteca não pôde ser lida")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
            });
            return actions;
        }
        Load::Ready(library) => {
            library_header(ui, world, library, &mut actions);
            ui.add_space(12.0);
            let needle = window.library_filter.trim().to_lowercase();
            let docs: Vec<&vnp_core::state::LibraryDoc> = library
                .docs
                .iter()
                .filter(|doc| {
                    needle.is_empty()
                        || doc.title.to_lowercase().contains(&needle)
                        || doc.author.to_lowercase().contains(&needle)
                        || doc.tags.iter().any(|tag| tag.contains(&needle))
                })
                .collect();
            if docs.is_empty() {
                widgets::empty(
                    ui,
                    if needle.is_empty() {
                        "A biblioteca está vazia"
                    } else {
                        "Nada corresponde à procura"
                    },
                    "Coloca PDFs em library/; esta página lê-os sem os alterar.",
                );
                return actions;
            }
            let columns = [
                Column::new("Título"),
                Column::new("Autor").optional(),
                Column::at("Ano", 64.0),
                Column::new("Etiquetas").optional(),
                Column::at("Tamanho", 92.0).right(),
                Column::new("Pasta").optional(),
                Column::at("", 150.0),
            ];
            widgets::table(
                ui,
                &columns,
                &docs,
                |_| false,
                |cells, doc| {
                    cells.strong(&doc.title);
                    cells.muted(&doc.author);
                    cells.mono(&doc.year);
                    let tags = if doc.tags.is_empty() {
                        "—".to_owned()
                    } else {
                        doc.tags.join(" · ")
                    };
                    cells.muted(&tags);
                    cells.total(&format_bytes(doc.size));
                    cells.muted(if doc.folder.is_empty() {
                        "raiz"
                    } else {
                        &doc.folder
                    });
                    cells.custom(|ui| {
                        if widgets::chip(ui, false, "ler").clicked() {
                            actions.push(Action::OpenDocument(doc.rel.clone()));
                        }
                        if widgets::chip(ui, false, "sistema").clicked()
                            && let Some(folder) = &world.paths.library
                        {
                            let path = Path::new(folder).join(&doc.rel);
                            actions.push(Action::OpenPath(path.display().to_string()));
                        }
                    });
                },
            );
            ui.add_space(8.0);
            widgets::footnote(
                ui,
                "O leitor abre o PDF dentro da janela: o texto vem do vn-pdf e a página é \
                 desenhada pelo hayro. Nada é escrito no ficheiro.",
            );
        }
    }
    actions
}

fn library_header(ui: &mut Ui, world: &World, library: &LibraryState, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                widgets::micro_label(ui, "Biblioteca", theme::palette(ui.ctx()).text_4);
                widgets::path(ui, library.folder.as_deref().unwrap_or("—"));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(folder) = &world.paths.library
                    && widgets::button(ui, "Abrir pasta").clicked()
                {
                    actions.push(Action::OpenPath(folder.clone()));
                }
                if widgets::button(ui, "Atualizar").clicked() {
                    actions.push(Action::RefreshAll);
                }
            });
        });
    });
}

/// The open document: one page drawn, its text one click away.
fn reader(
    window: &mut Window,
    ui: &mut Ui,
    world: &World,
    doc: &vnp_core::state::ReaderDocument,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let page = world.reader.page.min(doc.pages.len().saturating_sub(1));
    let total = doc.pages.len();
    let zoom = world.reader.zoom;
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            if widgets::button(ui, "Biblioteca").clicked() {
                actions.push(Action::ReaderClose);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(&doc.title).size(theme::BODY).strong());
                widgets::caption(
                    ui,
                    &format!("página {} de {total} · {:.0}%", page + 1, zoom * 100.0),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(folder) = &world.paths.library
                    && widgets::button(ui, "Abrir no sistema").clicked()
                {
                    let path = Path::new(folder).join(&doc.rel);
                    actions.push(Action::OpenPath(path.display().to_string()));
                }
                if widgets::button(ui, "−").clicked() {
                    actions.push(Action::ReaderZoom(((zoom - 0.25).max(0.5) * 100.0).round() as u16));
                }
                if widgets::button(ui, "+").clicked() {
                    actions.push(Action::ReaderZoom(((zoom + 0.25).min(3.0) * 100.0).round() as u16));
                }
                if widgets::chip(ui, window.reader_text, "texto").clicked() {
                    window.reader_text = !window.reader_text;
                }
            });
        });
        if !doc.problems.is_empty() {
            ui.add_space(4.0);
            widgets::caption(ui, &format!("O leitor avisou: {}", doc.problems.join("; ")));
        }
    });

    ui.add_space(10.0);
    if window.reader_text {
        if let Some(page_text) = doc.pages.get(page) {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(620.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(if page_text.text.trim().is_empty() {
                                "Esta página não tem texto; é uma imagem."
                            } else {
                                &page_text.text
                            })
                            .size(theme::BODY_SMALL)
                            .monospace(),
                        )
                        .selectable(true),
                    );
                });
        }
    } else {
        match &world.reader.image {
            Load::Ready(image) => {
                let key = (doc.rel.clone(), page, (zoom * 100.0).round() as u32);
                if window.reader_texture_key.as_ref() != Some(&key) {
                    let (width, height) = (image.width as usize, image.height as usize);
                    if width > 0 && height > 0 && image.rgba.len() == width * height * 4 {
                        let pixels = egui::ColorImage::from_rgba_unmultiplied([width, height], &image.rgba);
                        window.reader_texture = Some(ui.ctx().load_texture(
                            format!("reader-{}-{page}", doc.rel),
                            pixels,
                            egui::TextureOptions::LINEAR,
                        ));
                        window.reader_texture_key = Some(key);
                    }
                }
                if let Some(texture) = &window.reader_texture {
                    let size = texture.size_vec2();
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .max_height(640.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Image::new(egui::load::SizedTexture::from_handle(texture))
                                    .fit_to_exact_size(size),
                            );
                        });
                } else {
                    widgets::caption(ui, "A página não pôde ser desenhada.");
                }
            }
            Load::Loading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    widgets::caption(ui, "A desenhar a página…");
                });
            }
            Load::Failed(reason) => {
                widgets::accented_card(ui, Tone::Warn, |ui| {
                    ui.label(RichText::new("A página não pôde ser desenhada").strong());
                    widgets::caption(ui, reason);
                    if let Some(page_text) = doc.pages.get(page)
                        && !page_text.text.trim().is_empty()
                    {
                        widgets::caption(ui, "O texto da página está disponível no botão «texto».");
                    }
                });
            }
            Load::Unknown => {
                widgets::caption(ui, "Ainda não há página desenhada.");
            }
        }
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if widgets::button_enabled(ui, "← Anterior", page > 0).clicked() {
            actions.push(Action::ReaderPage(page.saturating_sub(1)));
        }
        if widgets::button_enabled(ui, "Seguinte →", page + 1 < total).clicked() {
            actions.push(Action::ReaderPage(page + 1));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::caption(ui, &format!("{} página(s)", total));
        });
    });
    actions
}

/// Markdown to PDF.
pub fn process(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    let dropped = ui.ctx().input(|input| {
        input.raw.dropped_files.iter().find_map(|file| {
            let path = file.path();
            (!path.as_os_str().is_empty()).then(|| path.to_path_buf())
        })
    });
    if let Some(path) = dropped {
        window.docproc_input = path.display().to_string();
    }

    widgets::card(ui, |ui| {
        widgets::micro_label(ui, "Fonte", theme::palette(ui.ctx()).text_4);
        ui.add(
            egui::TextEdit::singleline(&mut window.docproc_input)
                .hint_text("um ficheiro .md ou uma pasta")
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(9, 6)),
        );
        widgets::caption(
            ui,
            "Arrasta um ficheiro ou uma pasta para esta janela, ou escreve o caminho.",
        );
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            widgets::micro_label(ui, "Papel", theme::palette(ui.ctx()).text_4);
            for paper in [Paper::A4, Paper::Letter] {
                if widgets::chip(ui, window.docproc_paper == paper, paper.label()).clicked() {
                    window.docproc_paper = paper;
                }
            }
            ui.add_space(8.0);
            widgets::micro_label(ui, "Corpo", theme::palette(ui.ctx()).text_4);
            for size in [10_u8, 11, 12] {
                if widgets::chip(ui, window.docproc_font == size, &format!("{size} pt")).clicked() {
                    window.docproc_font = size;
                }
            }
            ui.add_space(8.0);
            widgets::micro_label(ui, "Margem", theme::palette(ui.ctx()).text_4);
            for margin in [19_u16, 25, 32] {
                if widgets::chip(ui, window.docproc_margin == margin, &format!("{margin} mm")).clicked() {
                    window.docproc_margin = margin;
                }
            }
            ui.add_space(8.0);
            if widgets::chip(ui, window.docproc_black_links, "ligações pretas").clicked() {
                window.docproc_black_links = !window.docproc_black_links;
            }
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let ready = !window.docproc_input.trim().is_empty() && !matches!(world.docproc, Load::Loading);
            if widgets::primary_button_enabled(ui, "Converter", ready).clicked() {
                actions.push(Action::ConvertMarkdown {
                    input: window.docproc_input.trim().to_owned(),
                    options: ConvertOptions {
                        paper: window.docproc_paper,
                        font_size: window.docproc_font,
                        margin_mm: window.docproc_margin,
                        link_colour: if window.docproc_black_links {
                            LinkColour::Black
                        } else {
                            LinkColour::Blue
                        },
                    },
                });
            }
            if let Load::Ready(report) = &world.docproc
                && widgets::button(ui, "Abrir pasta").clicked()
            {
                actions.push(Action::OpenPath(report.folder.clone()));
            }
        });
    });

    ui.add_space(12.0);
    match &world.docproc {
        Load::Unknown => {
            widgets::footnote(
                ui,
                "O Markdown é convertido nesta janela: sem pandoc, sem TeX e sem contentor. \
                 Os PDFs ficam numa pasta nova no Ambiente de Trabalho.",
            );
        }
        Load::Loading => {
            ui.horizontal(|ui| {
                ui.spinner();
                widgets::caption(ui, "A converter…");
            });
        }
        Load::Failed(reason) => {
            widgets::accented_card(ui, Tone::Danger, |ui| {
                ui.label(RichText::new("A conversão falhou").size(theme::BODY).strong());
                widgets::caption(ui, reason);
            });
        }
        Load::Ready(report) => {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        widgets::micro_label(ui, "Saída", theme::palette(ui.ctx()).text_4);
                        widgets::path(ui, &report.folder);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        widgets::caption(
                            ui,
                            &format!(
                                "{} ficheiro(s) · {} aviso(s)",
                                report.files.len(),
                                report.warnings
                            ),
                        );
                    });
                });
            });
            ui.add_space(10.0);
            let columns = [Column::new("Fonte"), Column::new("PDF")];
            widgets::table(
                ui,
                &columns,
                &report.files,
                |_| false,
                |cells, file| {
                    cells.muted(&file.source);
                    cells.strong(
                        Path::new(&file.output)
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or(&file.output),
                    );
                },
            );
        }
    }
    actions
}

/// The Desktop downloads.
pub fn downloads(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    match &world.downloads {
        Load::Unknown | Load::Loading => {
            widgets::caption(ui, "A ler o Ambiente de Trabalho…");
            return actions;
        }
        Load::Failed(reason) => {
            widgets::accented_card(ui, Tone::Danger, |ui| {
                ui.label(
                    RichText::new("Não consegui ler a pasta")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
            });
            return actions;
        }
        Load::Ready(downloads) => {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        widgets::micro_label(ui, "Pasta de saída", theme::palette(ui.ctx()).text_4);
                        widgets::path(ui, downloads.folder.as_deref().unwrap_or("—"));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, "Abrir descarregador").clicked() {
                            actions.push(Action::OpenDownloader);
                        }
                        if let Some(folder) = &downloads.folder
                            && widgets::button(ui, "Abrir pasta").clicked()
                        {
                            actions.push(Action::OpenPath(folder.clone()));
                        }
                    });
                });
            });
            ui.add_space(12.0);
            if downloads.files.is_empty() {
                widgets::empty(
                    ui,
                    "Ainda não há transferências",
                    "O descarregador guarda MP3, WAV e MP4 diretamente no Ambiente de Trabalho. \
                     Abre-o, cola um link e o ficheiro aparece aqui.",
                );
                return actions;
            }
            let columns = [
                Column::new("Ficheiro"),
                Column::at("Tipo", 70.0),
                Column::at("Tamanho", 100.0).right(),
                Column::at("Modificado", 150.0).optional(),
                Column::at("", 130.0),
            ];
            widgets::table(
                ui,
                &columns,
                &downloads.files,
                |_| false,
                |cells, file| {
                    cells.strong(&file.name);
                    cells.mono(&file.extension.to_uppercase());
                    cells.total(&format_bytes(file.size));
                    cells.date(&file.modified);
                    cells.custom(|ui| {
                        ui.horizontal(|ui| {
                            if widgets::chip(ui, false, "abrir").clicked()
                                && let Some(folder) = &downloads.folder
                            {
                                actions.push(Action::OpenPath(
                                    Path::new(folder).join(&file.name).display().to_string(),
                                ));
                            }
                            if widgets::chip(ui, false, "mostrar").clicked()
                                && let Some(folder) = &downloads.folder
                            {
                                actions.push(Action::RevealPath(
                                    Path::new(folder).join(&file.name).display().to_string(),
                                ));
                            }
                        });
                    });
                },
            );
            let _ = window;
        }
    }
    actions
}
