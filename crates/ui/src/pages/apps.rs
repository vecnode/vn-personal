//! Documentos, Transferências and Processar.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};

use vn_core::bytes::format_bytes;
use vnp_core::docproc::{ConvertOptions, LinkColour, Paper, Template};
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

/// The extensions this page treats as Markdown.
const MARKDOWN_EXTENSIONS: [&str; 5] = ["md", "markdown", "mdown", "mkd", "mkdn"];

/// Markdown to PDF.
pub fn process(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    let hovering = hovered_names(ui.ctx());
    let dropped: Vec<PathBuf> = ui.ctx().input(|input| {
        input
            .raw
            .dropped_files
            .iter()
            .map(|file| file.path().to_path_buf())
            .filter(|path| !path.as_os_str().is_empty())
            .collect()
    });
    if !dropped.is_empty() {
        accept_drop(window, &dropped);
    }

    drop_zone(window, ui, &hovering);
    if let Some(note) = &window.docproc_drop_note {
        ui.add_space(6.0);
        widgets::caption(ui, note);
    }
    ui.add_space(12.0);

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
            "Larga ficheiros ou uma pasta na zona acima, ou escreve o caminho. \
             Uma pasta converte todos os .md que tem dentro; vários ficheiros são um só \
             PDF, pela ordem da sequência.",
        );
        ui.horizontal(|ui| {
            if widgets::button(ui, "Adicionar à sequência").clicked() {
                let text = window.docproc_input.trim().to_owned();
                if !text.is_empty() && !window.docproc_dropped.contains(&text) {
                    window.docproc_dropped.push(text);
                    window.docproc_input.clear();
                }
            }
            if !window.docproc_dropped.is_empty() && widgets::button(ui, "Limpar sequência").clicked() {
                window.docproc_dropped.clear();
            }
        });
        if !window.docproc_dropped.is_empty() {
            ui.add_space(8.0);
            let mut up = None;
            let mut down = None;
            let mut remove = None;
            for (index, path) in window.docproc_dropped.iter().enumerate() {
                ui.horizontal(|ui| {
                    widgets::micro_label(ui, &format!("{:02}", index + 1), theme::palette(ui.ctx()).text_4);
                    ui.label(file_name(path));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, "×").clicked() {
                            remove = Some(index);
                        }
                        if widgets::button(ui, "↓").clicked() {
                            down = Some(index);
                        }
                        if widgets::button(ui, "↑").clicked() {
                            up = Some(index);
                        }
                    });
                });
            }
            if let Some(index) = up
                && index > 0
            {
                window.docproc_dropped.swap(index, index - 1);
            }
            if let Some(index) = down
                && index + 1 < window.docproc_dropped.len()
            {
                window.docproc_dropped.swap(index, index + 1);
            }
            if let Some(index) = remove {
                window.docproc_dropped.remove(index);
            }
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            widgets::micro_label(ui, "Modelo", theme::palette(ui.ctx()).text_4);
            for template in Template::ALL {
                if widgets::chip(ui, window.docproc_template == template, template.label()).clicked() {
                    window.docproc_template = template;
                }
            }
        });
        widgets::caption(ui, window.docproc_template.blurb());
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
            ui.add_space(8.0);
            if widgets::chip(ui, window.docproc_page_numbers, "números de página").clicked() {
                window.docproc_page_numbers = !window.docproc_page_numbers;
            }
            ui.add_space(8.0);
            if widgets::chip(ui, window.docproc_clickable_links, "ligações clicáveis").clicked() {
                window.docproc_clickable_links = !window.docproc_clickable_links;
            }
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let mut inputs = window.docproc_dropped.clone();
            if inputs.is_empty() {
                let typed = window.docproc_input.trim();
                if !typed.is_empty() {
                    inputs.push(typed.to_owned());
                }
            }
            let ready = !inputs.is_empty() && !matches!(world.docproc, Load::Loading);
            if widgets::primary_button_enabled(ui, "Converter", ready).clicked() {
                actions.push(Action::ConvertMarkdown {
                    inputs,
                    options: ConvertOptions {
                        paper: window.docproc_paper,
                        font_size: window.docproc_font,
                        margin_mm: window.docproc_margin,
                        link_colour: if window.docproc_black_links {
                            LinkColour::Black
                        } else {
                            LinkColour::Blue
                        },
                        page_numbers: window.docproc_page_numbers,
                        clickable_links: window.docproc_clickable_links,
                        ..ConvertOptions::for_template(window.docproc_template)
                    },
                    output: None,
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
                 Os PDFs ficam em output/, ao lado do executável; se o Windows recusar essa \
                 pasta, a janela pergunta onde os guardar.",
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
            let columns = [Column::new("Fonte"), Column::new("PDF"), Column::at("", 150.0)];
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
                    cells.custom(|ui| {
                        ui.horizontal(|ui| {
                            if widgets::chip(ui, false, "abrir").clicked() {
                                actions.push(Action::OpenPath(file.output.clone()));
                            }
                            if widgets::chip(ui, false, "mostrar").clicked() {
                                actions.push(Action::RevealPath(file.output.clone()));
                            }
                        });
                    });
                },
            );
        }
    }
    if let Some(prompt) = &world.docproc_prompt {
        folder_prompt(window, ui, prompt, &mut actions);
    }
    actions
}

/// The folder prompt: what Windows refused, on the page first, then a modal that asks where
/// the PDFs should go.
///
/// The conversion cannot guess a replacement: the Desktop of a lowered-integrity window, a
/// folder owned by another account and a read-only drive all refuse for different reasons,
/// and a PDF filed somewhere the person did not choose is a worse outcome than a question.
fn folder_prompt(
    window: &mut Window,
    ui: &mut Ui,
    prompt: &vnp_core::docproc::FolderPrompt,
    actions: &mut Vec<Action>,
) {
    widgets::accented_card(ui, Tone::Warn, |ui| {
        ui.label(
            RichText::new("O Windows recusou a pasta dos PDFs")
                .size(theme::BODY)
                .strong(),
        );
        widgets::caption(ui, &format!("{} · {}", prompt.refused, prompt.reason));
        ui.add_space(6.0);
        widgets::caption(
            ui,
            "Escolhe outra pasta na janela: os PDFs ficam lá, numa pasta nova.",
        );
    });

    // The field follows the prompt, not every frame: a new refused folder refills it, a
    // retry of the folder the person just typed keeps what they typed. It starts on the
    // Desktop, so the field is never empty even when no folder answered the write test.
    if window.docproc_prompt_for.as_deref() != Some(prompt.refused.as_str()) {
        if window.docproc_output.trim() != prompt.refused {
            window.docproc_output = if prompt.default.trim().is_empty() {
                prompt.refused.clone()
            } else {
                prompt.default.clone()
            };
        }
        window.docproc_prompt_for = Some(prompt.refused.clone());
    }

    let labels = vn_ui::labels::Labels {
        close: "fechar",
        ..vn_ui::labels::Labels::ENGLISH
    };
    let shown = vn_ui::modal::show_with(
        ui.ctx(),
        "docproc-folder",
        "Escolher a pasta dos PDFs",
        vn_ui::modal::Size::width(560.0),
        &labels,
        |ui| {
            widgets::caption(
                ui,
                &format!(
                    "Não consegui escrever em {}. {}. Indica uma pasta onde esta janela possa \
                     escrever; os PDFs ficam lá, dentro de uma pasta nova.",
                    prompt.refused, prompt.reason
                ),
            );
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut window.docproc_output)
                    .hint_text("uma pasta, por exemplo C:\\Users\\…\\Documents")
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(9, 6)),
            );
            if !prompt.suggested.is_empty() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for suggestion in &prompt.suggested {
                        let selected = window.docproc_output.trim() == suggestion;
                        if widgets::chip(ui, selected, suggestion).clicked() {
                            window.docproc_output = suggestion.clone();
                        }
                    }
                });
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let chosen = window.docproc_output.trim().to_owned();
                if widgets::primary_button_enabled(ui, "Guardar aqui", !chosen.is_empty()).clicked() {
                    actions.push(Action::ConvertMarkdown {
                        inputs: prompt.sources.clone(),
                        options: prompt.options,
                        output: Some(chosen),
                    });
                }
                if widgets::button(ui, "Cancelar").clicked() {
                    actions.push(Action::DismissConvertPrompt);
                }
            });
        },
    );
    if shown.closed {
        actions.push(Action::DismissConvertPrompt);
    }
}

/// The drop target: a dashed area the whole page reads as "put a document here".
///
/// It is drawn from the window's state and from what the pointer is carrying, and it
/// writes only the window's own fields: the conversion itself is an [`Action`].
fn drop_zone(window: &mut Window, ui: &mut Ui, hovering: &[String]) {
    let palette = theme::palette(ui.ctx());
    let hot = !hovering.is_empty();
    let border = if hot { palette.accent } else { palette.border_2 };
    let (title, subtitle) = if hot {
        let subtitle = match hovering {
            [one] => one.clone(),
            many => format!("{} ficheiros", many.len()),
        };
        ("Larga para processar".to_owned(), subtitle)
    } else if window.docproc_dropped.is_empty() {
        (
            "Arrasta ficheiros Markdown para aqui".to_owned(),
            "ou escreve o caminho abaixo · .md, .markdown, .mdown".to_owned(),
        )
    } else {
        (
            format!(
                "{} ficheiro(s) Markdown carregado(s)",
                window.docproc_dropped.len()
            ),
            "larga outros para juntar à sequência".to_owned(),
        )
    };

    let response = egui::Frame::new()
        .fill(if hot { palette.accent_bg } else { palette.surface_2 })
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(theme::radius())
        .inner_margin(egui::Margin::symmetric(18, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                crate::icons::inline(
                    ui,
                    crate::icons::Icon::Document,
                    24.0,
                    if hot { palette.accent } else { palette.text_3 },
                );
                ui.add_space(6.0);
                ui.label(RichText::new(&title).size(theme::BODY).strong().color(if hot {
                    palette.accent
                } else {
                    palette.text_2
                }));
                ui.label(
                    RichText::new(&subtitle)
                        .size(theme::CAPTION)
                        .color(palette.text_3),
                );
                if window.docproc_dropped.is_empty() {
                    return;
                }
                ui.add_space(10.0);
                if widgets::chip(ui, false, "limpar").clicked() {
                    window.docproc_dropped.clear();
                    window.docproc_drop_note = None;
                }
            });
        });

    // A dashed edge is the one thing a frame cannot express; it is what reads as a target
    // rather than as one more card.
    let rect = response.response.rect;
    ui.painter().add(egui::Shape::dashed_line(
        &[
            rect.left_bottom(),
            rect.right_bottom(),
            rect.right_top(),
            rect.left_top(),
            rect.left_bottom(),
        ],
        egui::Stroke::new(1.0, border),
        4.0,
        3.0,
    ));
}

/// Take what a drop brought in: Markdown files (and folders) are loaded, the rest is named.
///
/// A folder has no extension, so an extensionless path is offered to the converter as a
/// folder; every other extension has to be Markdown to reach the form.
fn accept_drop(window: &mut Window, dropped: &[PathBuf]) {
    let mut accepted: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for path in dropped {
        let text = path.display().to_string();
        if is_markdown(path) || path.extension().is_none() {
            if !accepted.contains(&text) {
                accepted.push(text);
            }
        } else {
            let name = file_name(&text);
            if !refused.contains(&name) {
                refused.push(name);
            }
        }
    }
    if accepted.is_empty() {
        window.docproc_drop_note = Some(format!(
            "Só aceito Markdown: {} não é .md nem uma pasta.",
            refused.join(", ")
        ));
        return;
    }
    for text in accepted {
        if !window.docproc_dropped.contains(&text) {
            window.docproc_dropped.push(text);
        }
    }
    window.docproc_drop_note =
        (!refused.is_empty()).then(|| format!("Ficou de fora: {} — só Markdown.", refused.join(", ")));
}

/// Whether a path ends in one of the Markdown extensions, in any case.
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            MARKDOWN_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

/// The last component of a path, for a chip or a sentence.
fn file_name(value: &str) -> String {
    Path::new(value)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(value)
        .to_owned()
}

/// The names of the files the pointer is carrying, when the platform says.
fn hovered_names(ctx: &egui::Context) -> Vec<String> {
    ctx.input(|input| {
        input
            .raw
            .hovered_files
            .iter()
            .filter_map(|file| file.path.as_ref())
            .map(|path| file_name(&path.display().to_string()))
            .collect()
    })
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
                    "Cola um link acima. O ficheiro original fica no Ambiente de Trabalho, \
                     sem conversão e sem serviços pelo meio.",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_markdown_file_is_recognised_in_any_case() {
        assert!(is_markdown(Path::new("notes.md")));
        assert!(is_markdown(Path::new("C:\\docs\\NOTES.MD")));
        assert!(is_markdown(Path::new("a.markdown")));
        assert!(is_markdown(Path::new("a.mdown")));
        assert!(!is_markdown(Path::new("a.pdf")));
        assert!(!is_markdown(Path::new("a")));
    }

    #[test]
    fn a_drop_loads_the_markdown_and_names_what_it_refused() {
        let context = egui::Context::default();
        let world = World::default();
        let mut window = Window::new(&context, &world, vn_shell::logs::Logs::new(None));
        let folder = std::env::temp_dir();
        let one = folder.join("one.md");
        let two = folder.join("two.pdf");
        let three = folder.join("three.md");

        accept_drop(&mut window, &[one.clone(), two.clone(), three.clone()]);
        assert!(window.docproc_input.is_empty(), "a drop fills the sequence");
        assert_eq!(
            window.docproc_dropped,
            vec![one.display().to_string(), three.display().to_string()]
        );
        assert!(
            window
                .docproc_drop_note
                .as_deref()
                .unwrap_or_default()
                .contains("two.pdf")
        );

        // A drop with nothing acceptable leaves the source that is already loaded alone and
        // says why, instead of emptying the form.
        let photo = folder.join("photo.png");
        accept_drop(&mut window, &[photo]);
        assert!(window.docproc_input.is_empty());
        assert!(
            window
                .docproc_drop_note
                .as_deref()
                .unwrap_or_default()
                .contains("photo.png")
        );
    }

    #[test]
    fn a_folder_is_accepted_without_an_extension() {
        let context = egui::Context::default();
        let world = World::default();
        let mut window = Window::new(&context, &world, vn_shell::logs::Logs::new(None));
        let folder = std::env::temp_dir().join("notes");
        accept_drop(&mut window, std::slice::from_ref(&folder));
        assert_eq!(window.docproc_dropped, vec![folder.display().to_string()]);
        assert!(window.docproc_drop_note.is_none());
    }
}
