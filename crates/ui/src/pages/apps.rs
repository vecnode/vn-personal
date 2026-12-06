//! Documentos, Transferências and Processar.

use std::path::Path;

use egui::{RichText, Ui};

use vn_core::bytes::format_bytes;
use vnp_core::docproc::{ConvertOptions, LinkColour, Paper};
use vnp_core::state::{LibraryState, Load};

use crate::action::Action;
use crate::app::Window;
use crate::theme;
use crate::widgets::{self, Column, Tone};
use crate::world::World;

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

/// The link field, its progress and its result.
fn download_form(window: &mut Window, ui: &mut Ui, world: &World, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        widgets::micro_label(ui, "Link", theme::palette(ui.ctx()).text_4);
        ui.add(
            egui::TextEdit::singleline(&mut window.download_url)
                .hint_text("https://…/video.mp4, .m3u8, ou uma página com <video>")
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(9, 6)),
        );
        widgets::caption(
            ui,
            "Liga directamente à fonte: sem yt-dlp, sem ffmpeg e sem conversão. \
             Páginas que exigem JavaScript, assinaturas ou DRM não são suportadas.",
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let ready = !window.download_url.trim().is_empty() && !world.download.running;
            if widgets::primary_button_enabled(ui, "Descarregar", ready).clicked() {
                actions.push(Action::DownloadMedia(window.download_url.trim().to_owned()));
            }
            if world.download.running {
                ui.spinner();
                if let Some(total) = world.download.total.filter(|total| *total > 0) {
                    let fraction = (world.download.received as f32 / total as f32).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .desired_width(220.0)
                            .show_percentage(),
                    );
                } else {
                    widgets::caption(
                        ui,
                        &format!("{} recebidos", format_bytes(world.download.received)),
                    );
                }
            }
        });
        if let Some(file) = &world.download.file {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                widgets::caption(ui, "Guardado em");
                widgets::path(ui, file);
                if widgets::chip(ui, false, "abrir").clicked() {
                    actions.push(Action::OpenPath(file.clone()));
                }
                if widgets::chip(ui, false, "mostrar").clicked() {
                    actions.push(Action::RevealPath(file.clone()));
                }
            });
        }
        if let Some(error) = &world.download.error {
            ui.add_space(6.0);
            widgets::caption(ui, error);
        }
    });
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
            download_form(window, ui, world, &mut actions);
            ui.add_space(12.0);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        widgets::micro_label(ui, "Pasta de saída", theme::palette(ui.ctx()).text_4);
                        widgets::path(ui, downloads.folder.as_deref().unwrap_or("—"));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
