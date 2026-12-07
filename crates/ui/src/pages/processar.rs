//! Processar: the source queue, the PDF controls, the template and its preview.

use std::path::Path;

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui};

use vnp_core::docproc::{Paper, Template};
use vnp_core::state::Load;

use crate::action::Action;
use crate::app::Window;
use crate::switch::switch;
use crate::theme;
use crate::widgets::{self, Column, Tone};
use crate::world::World;

/// The page's three columns, and the width below which they stack.
const SIDE_WIDTH: f32 = 318.0;
const PREVIEW_WIDTH: f32 = 350.0;
const STACK_BELOW: f32 = 1080.0;

/// Draw the page.
pub(super) fn show(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    if let Some(note) = window.docproc_drop_note.clone() {
        widgets::caption(ui, &note);
        ui.add_space(6.0);
    }

    let total = ui.available_width();
    if total < STACK_BELOW {
        source_card(window, ui);
        ui.add_space(12.0);
        pdf_card(window, ui);
        ui.add_space(12.0);
        model_card(window, ui);
        ui.add_space(12.0);
        preview_card(window, ui);
    } else {
        let middle = (total - SIDE_WIDTH - PREVIEW_WIDTH - 32.0).max(340.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(SIDE_WIDTH, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(SIDE_WIDTH);
                    source_card(window, ui);
                    ui.add_space(16.0);
                    pdf_card(window, ui);
                },
            );
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(
                egui::vec2(middle, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(middle);
                    model_card(window, ui);
                },
            );
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(
                egui::vec2(PREVIEW_WIDTH, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_width(PREVIEW_WIDTH);
                    preview_card(window, ui);
                },
            );
        });
    }

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let mut inputs = window.docproc_dropped.clone();
        if inputs.is_empty() {
            let typed = window.docproc_input.trim();
            if !typed.is_empty() {
                inputs.push(typed.to_owned());
            }
        }
        let ready = !inputs.is_empty() && !matches!(world.docproc, Load::Loading);
        if widgets::primary_button_enabled(ui, "Converter em PDF", ready).clicked() {
            let output = window.docproc_output_dir.trim();
            actions.push(Action::ConvertMarkdown {
                inputs,
                options: window.docproc_options(),
                output: (!output.is_empty()).then(|| output.to_owned()),
            });
        }
        if let Load::Ready(report) = &world.docproc
            && widgets::button(ui, "Abrir pasta").clicked()
        {
            actions.push(Action::OpenPath(report.folder.clone()));
        }
    });

    if window.docproc_preview {
        preview_modal(window, ui.ctx());
    }

    ui.add_space(14.0);
    result(ui, world, &mut actions);
    actions
}

/// What the last conversion produced, and how to open each file.
fn result(ui: &mut Ui, world: &World, actions: &mut Vec<Action>) {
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
}

/// The source queue: ordered, reorderable, and the field that appends to it.
fn source_card(window: &mut Window, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::micro_label(ui, "Fonte", theme::palette(ui.ctx()).text_4);
            ui.label(
                RichText::new(format!(
                    "{} ficheiro{}",
                    window.docproc_dropped.len(),
                    if window.docproc_dropped.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                ))
                .size(theme::CAPTION)
                .color(theme::palette(ui.ctx()).accent),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !window.docproc_dropped.is_empty() && widgets::button(ui, "limpar").clicked() {
                    window.docproc_dropped.clear();
                }
            });
        });
        ui.add_space(6.0);
        ui.separator();

        let mut up = None;
        let mut down = None;
        let mut remove = None;
        for (index, path) in window.docproc_dropped.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{:02}", index + 1))
                        .monospace()
                        .size(theme::CAPTION)
                        .color(theme::palette(ui.ctx()).accent),
                );
                ui.label(
                    RichText::new(file_name(path))
                        .size(theme::BODY_SMALL)
                        .color(theme::palette(ui.ctx()).text_2),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if row_button(ui, "×") {
                        remove = Some(index);
                    }
                    if row_button(ui, "↓") {
                        down = Some(index);
                    }
                    if row_button(ui, "↑") {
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

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 94.0).max(120.0);
            ui.add(
                egui::TextEdit::singleline(&mut window.docproc_input)
                    .hint_text("um ficheiro .md ou uma pasta")
                    .desired_width(width)
                    .margin(egui::Margin::symmetric(8, 5)),
            );
            if widgets::button(ui, "Adicionar").clicked() {
                let text = window.docproc_input.trim().to_owned();
                if !text.is_empty() && !window.docproc_dropped.contains(&text) {
                    window.docproc_dropped.push(text);
                    window.docproc_input.clear();
                }
            }
        });
        ui.add_space(8.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::hover());
        let palette = theme::palette(ui.ctx());
        ui.painter().rect_stroke(
            rect,
            theme::radius_small(),
            Stroke::new(1.0, palette.border_2),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "larga ficheiros .md para juntar",
            FontId::proportional(theme::CAPTION),
            palette.text_4,
        );
    });
}

/// The PDF-level choices: paper, links, footer, output.
fn pdf_card(window: &mut Window, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::micro_label(ui, "PDF", theme::palette(ui.ctx()).text_4);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} página(s)", page_kinds(window).len()))
                        .size(theme::CAPTION)
                        .color(theme::palette(ui.ctx()).accent),
                );
            });
        });
        ui.horizontal_wrapped(|ui| {
            widgets::micro_label(ui, "Papel", theme::palette(ui.ctx()).text_4);
            for paper in [Paper::A4, Paper::Letter] {
                if widgets::chip(ui, window.docproc_paper == paper, paper.label()).clicked() {
                    window.docproc_paper = paper;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            widgets::micro_label(ui, "Ligações", theme::palette(ui.ctx()).text_4);
            if widgets::chip(ui, window.docproc_black_links, "pretas").clicked() {
                window.docproc_black_links = true;
            }
            if widgets::chip(ui, !window.docproc_black_links, "azuis").clicked() {
                window.docproc_black_links = false;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if switch(ui, window.docproc_page_numbers, "n.º de página") {
                window.docproc_page_numbers = !window.docproc_page_numbers;
            }
            if switch(ui, window.docproc_clickable_links, "clicáveis") {
                window.docproc_clickable_links = !window.docproc_clickable_links;
            }
            if switch(ui, window.docproc_open_after, "abrir no fim") {
                window.docproc_open_after = !window.docproc_open_after;
            }
        });
        ui.add_space(8.0);
        widgets::field(
            ui,
            "Saída",
            "output/ ao lado do executável",
            &mut window.docproc_output_dir,
        );
    });
}

/// The document identity, the template tiles and the template's own knobs.
fn model_card(window: &mut Window, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::micro_label(ui, "Modelo", theme::palette(ui.ctx()).text_4);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, if window.docproc_editor { "fechar" } else { "editar" }).clicked() {
                    window.docproc_editor = !window.docproc_editor;
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 8.0) / 2.0;
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    widgets::field(ui, "Título", "título do documento", &mut window.docproc_title);
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    widgets::field(ui, "Autor", "autor", &mut window.docproc_author);
                },
            );
        });
        ui.add_space(10.0);
        ui.columns(2, |columns| {
            for (index, template) in Template::ALL.into_iter().enumerate() {
                if template_tile(&mut columns[index], window, template) {
                    window.docproc_template = template;
                    let spec = template.spec();
                    let flow = spec.flow;
                    window.docproc_cover = flow.cover;
                    window.docproc_contents = flow.contents;
                    window.docproc_numbered = flow.numbered_sections;
                    window.docproc_section_break = flow.section_break;
                    window.docproc_font = spec.typeface.body_pt;
                    window.docproc_margin = spec.frame.margin_mm;
                    window.docproc_leading = (spec.typeface.leading * 100.0).round() as u16;
                }
            }
        });
        if window.docproc_editor {
            ui.add_space(10.0);
            ui.separator();
            let palette = theme::palette(ui.ctx());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Margem").size(theme::CAPTION).color(palette.text_2));
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = Some(palette.accent);
                    ui.add(
                        egui::Slider::new(&mut window.docproc_margin, 15..=35)
                            .suffix(" mm")
                            .show_value(true),
                    );
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Corpo").size(theme::CAPTION).color(palette.text_2));
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = Some(palette.accent);
                    ui.add(
                        egui::Slider::new(&mut window.docproc_font, 9..=14)
                            .suffix(" pt")
                            .show_value(true),
                    );
                });
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Entrelinha")
                        .size(theme::CAPTION)
                        .color(palette.text_2),
                );
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = Some(palette.accent);
                    ui.add(
                        egui::Slider::new(&mut window.docproc_leading, 130..=180)
                            .suffix("%")
                            .show_value(true),
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if switch(ui, window.docproc_cover, "capa") {
                    window.docproc_cover = !window.docproc_cover;
                }
                if switch(ui, window.docproc_contents, "índice") {
                    window.docproc_contents = !window.docproc_contents;
                }
                if switch(ui, window.docproc_numbered, "numeração") {
                    window.docproc_numbered = !window.docproc_numbered;
                }
                if switch(ui, window.docproc_section_break, "quebra por secção") {
                    window.docproc_section_break = !window.docproc_section_break;
                }
            });
            widgets::caption(
                ui,
                match window.docproc_template {
                    Template::Report => {
                        "Documento de trabalho: capa com moldura, índice paginado e secções numeradas. Só preto e branco."
                    }
                    Template::Folio => {
                        "Ensaio e artigo: uma coluna, sem capa, o título no topo da primeira página. Só preto e branco."
                    }
                },
            );
        }
    });
}

/// One template tile, with its miniature page.
fn template_tile(ui: &mut Ui, window: &Window, template: Template) -> bool {
    let palette = theme::palette(ui.ctx());
    let selected = window.docproc_template == template;
    let response = egui::Frame::new()
        .fill(if selected {
            palette.surface_3
        } else {
            palette.surface
        })
        .stroke(Stroke::new(
            1.0,
            if selected { palette.text } else { palette.border },
        ))
        .corner_radius(theme::radius())
        .inner_margin(egui::Margin::symmetric(9, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_thumb(ui, template);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(template.label())
                            .size(theme::BODY_SMALL)
                            .strong()
                            .color(palette.text),
                    );
                    widgets::caption(ui, template.blurb());
                });
            });
        })
        .response;
    response.interact(Sense::click()).clicked()
}

/// A small page outline, black and white.
fn draw_thumb(ui: &mut Ui, template: Template) {
    let palette = theme::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 60.0), Sense::hover());
    let white = Color32::WHITE;
    let ink = Color32::from_rgb(17, 17, 17);
    let line = Color32::from_rgb(215, 220, 228);
    ui.painter().rect_filled(rect, 2.0, white);
    ui.painter().rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, palette.border_2),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(6.0);
    if template == Template::Report {
        let frame = Rect::from_min_size(inner.min, egui::vec2(inner.width(), 17.0));
        for (a, b) in [
            (frame.left_top(), frame.right_top()),
            (frame.right_top(), frame.right_bottom()),
            (frame.right_bottom(), frame.left_bottom()),
            (frame.left_bottom(), frame.left_top()),
        ] {
            ui.painter().line_segment([a, b], Stroke::new(1.0, ink));
        }
        ui.painter().line_segment(
            [
                inner.left_top() + egui::vec2(6.0, 7.0),
                inner.left_top() + egui::vec2(20.0, 7.0),
            ],
            Stroke::new(2.0, ink),
        );
    } else {
        ui.painter().line_segment(
            [inner.left_top(), inner.left_top() + egui::vec2(22.0, 0.0)],
            Stroke::new(2.0, ink),
        );
    }
    for row in 0..4 {
        let y = inner.top() + 30.0 + row as f32 * 5.0;
        let right = inner.right() - if row == 3 { 14.0 } else { 0.0 };
        ui.painter().line_segment(
            [egui::pos2(inner.left(), y), egui::pos2(right, y)],
            Stroke::new(2.0, line),
        );
    }
}

/// Which pages the document currently has: 0 cover, 1 contents, 2 body.
fn page_kinds(window: &Window) -> Vec<usize> {
    let mut pages = Vec::new();
    if window.docproc_cover {
        pages.push(0);
    }
    if window.docproc_contents {
        pages.push(1);
    }
    pages.push(2);
    pages
}

/// Two page thumbnails and the way into the PDF preview.
fn preview_card(window: &mut Window, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::micro_label(ui, "Pré-visualização", theme::palette(ui.ctx()).text_4);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} página(s)", page_kinds(window).len()))
                        .size(theme::CAPTION)
                        .color(theme::palette(ui.ctx()).accent),
                );
            });
        });
        ui.add_space(6.0);
        let pages = page_kinds(window);
        let width = ((ui.available_width() - 10.0) / 2.0).max(100.0);
        let height = width * 297.0 / 210.0;
        let mut open = None;
        ui.horizontal(|ui| {
            if pages.iter().take(2).count() == 1 {
                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            }
            for (index, kind) in pages.iter().take(2).enumerate() {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
                draw_page(ui.painter(), rect, *kind, window);
                if response.clicked() {
                    open = Some(index);
                }
            }
        });
        ui.add_space(8.0);
        if widgets::button(ui, "Abrir pré-visualização").clicked() {
            open = Some(0);
        }
        if let Some(page) = open {
            window.docproc_preview = true;
            window.docproc_preview_page = page;
        }
    });
}

/// Draw one page of the document, black and white.
fn draw_page(painter: &egui::Painter, rect: Rect, kind: usize, window: &Window) {
    let page = Color32::WHITE;
    let ink = Color32::from_rgb(17, 17, 17);
    let muted = Color32::from_rgb(68, 68, 68);
    let rule = Color32::from_rgb(207, 214, 224);
    painter.rect_filled(rect, 2.0, page);
    painter.rect_stroke(rect, 2.0, Stroke::new(1.0, rule), egui::StrokeKind::Inside);
    let margin = (rect.width() * f32::from(window.docproc_margin) / 210.0).clamp(8.0, rect.width() * 0.2);
    let inner = rect.shrink(margin);
    let title = if window.docproc_title.trim().is_empty() {
        "Sem título".to_owned()
    } else {
        window.docproc_title.trim().to_owned()
    };
    let author = if window.docproc_author.trim().is_empty() {
        "Sem autor".to_owned()
    } else {
        window.docproc_author.trim().to_owned()
    };
    let body = (rect.width() / 30.0).clamp(6.0, 13.0);
    match kind {
        0 => {
            let frame = Rect::from_min_size(inner.min, egui::vec2(inner.width(), inner.height() * 0.42));
            for (a, b) in [
                (frame.left_top(), frame.right_top()),
                (frame.right_top(), frame.right_bottom()),
                (frame.right_bottom(), frame.left_bottom()),
                (frame.left_bottom(), frame.left_top()),
            ] {
                painter.line_segment([a, b], Stroke::new(1.2, ink));
            }
            let galley = painter.layout(
                title,
                FontId::proportional((body * 2.1).max(10.0)),
                ink,
                frame.width() - 14.0,
            );
            painter.galley(frame.left_top() + egui::vec2(7.0, 10.0), galley, ink);
            let mut y = frame.bottom() + body * 2.0;
            painter.text(
                egui::pos2(inner.left(), y),
                Align2::LEFT_TOP,
                author,
                FontId::proportional(body),
                muted,
            );
            y += body * 1.4;
            painter.text(
                egui::pos2(inner.left(), y),
                Align2::LEFT_TOP,
                "2026-12-06",
                FontId::proportional(body),
                muted,
            );
            y += body * 2.0;
            painter.line_segment(
                [
                    egui::pos2(inner.left(), y),
                    egui::pos2(inner.left() + inner.width() * 0.42, y),
                ],
                Stroke::new(1.0, ink),
            );
        }
        1 => {
            painter.text(
                inner.left_top(),
                Align2::LEFT_TOP,
                "Índice",
                FontId::proportional((body * 2.0).max(10.0)),
                ink,
            );
            let mut y = inner.top() + body * 3.2;
            for (row, label) in ["Introdução", "Método", "Resultados"].iter().enumerate() {
                painter.text(
                    egui::pos2(inner.left(), y),
                    Align2::LEFT_TOP,
                    *label,
                    FontId::proportional(body),
                    ink,
                );
                if window.docproc_numbered {
                    painter.text(
                        egui::pos2(inner.right(), y),
                        Align2::RIGHT_TOP,
                        format!("{}", row + 1),
                        FontId::proportional(body),
                        ink,
                    );
                }
                painter.line_segment(
                    [
                        egui::pos2(inner.left(), y + body * 1.5),
                        egui::pos2(inner.right(), y + body * 1.5),
                    ],
                    Stroke::new(0.6, rule),
                );
                y += body * 2.6;
            }
        }
        _ => {
            let mut cursor = inner.top();
            if !window.docproc_cover {
                let galley = painter.layout(
                    title.clone(),
                    FontId::proportional((body * 2.0).max(9.0)),
                    ink,
                    inner.width(),
                );
                painter.galley(egui::pos2(inner.left(), cursor), galley, ink);
                cursor += body * 2.6;
                painter.text(
                    egui::pos2(inner.left(), cursor),
                    Align2::LEFT_TOP,
                    author.clone(),
                    FontId::proportional(body),
                    muted,
                );
                cursor += body * 1.8;
                painter.line_segment(
                    [
                        egui::pos2(inner.left(), cursor),
                        egui::pos2(inner.left() + inner.width() * 0.42, cursor),
                    ],
                    Stroke::new(1.0, ink),
                );
                cursor += body * 1.4;
            }
            painter.text(
                egui::pos2(inner.left(), cursor),
                Align2::LEFT_TOP,
                &title,
                FontId::proportional(body * 0.8),
                muted,
            );
            painter.text(
                egui::pos2(inner.right(), cursor),
                Align2::RIGHT_TOP,
                "Introdução",
                FontId::proportional(body * 0.8),
                muted,
            );
            painter.line_segment(
                [
                    egui::pos2(inner.left(), cursor + body * 1.7),
                    egui::pos2(inner.right(), cursor + body * 1.7),
                ],
                Stroke::new(0.7, rule),
            );
            let heading = if window.docproc_numbered {
                format!("1 {}", "Introdução")
            } else {
                "Introdução".to_owned()
            };
            painter.text(
                egui::pos2(inner.left(), cursor + body * 2.8),
                Align2::LEFT_TOP,
                heading,
                FontId::proportional((body * 1.9).max(10.0)),
                ink,
            );
            let paragraph = "Este relatório reúne o trabalho do ano: o que foi lido, o que foi escrito e o que ficou por fazer.";
            let galley = painter.layout(
                paragraph.to_owned(),
                FontId::proportional(body),
                Color32::from_rgb(34, 34, 34),
                inner.width(),
            );
            painter.galley(
                egui::pos2(inner.left(), cursor + body * 5.0),
                galley,
                Color32::from_rgb(34, 34, 34),
            );
            if window.docproc_page_numbers {
                painter.text(
                    egui::pos2(inner.right(), inner.bottom()),
                    Align2::RIGHT_BOTTOM,
                    format!("1 / {}", page_kinds(window).len()),
                    FontId::proportional(body * 0.8),
                    muted,
                );
            }
        }
    }
}

/// The PDF preview modal: one page at a time, with navigation.
fn preview_modal(window: &mut Window, ctx: &egui::Context) {
    let pages = page_kinds(window);
    let page = window.docproc_preview_page.min(pages.len().saturating_sub(1));
    let labels = vn_ui::labels::Labels {
        close: "fechar",
        ..vn_ui::labels::Labels::ENGLISH
    };
    let mut navigate: Option<isize> = None;
    let shown = vn_ui::modal::show_with(
        ctx,
        "docproc-preview",
        "Pré-visualização do PDF",
        vn_ui::modal::Size::width(900.0),
        &labels,
        |ui| {
            ui.horizontal(|ui| {
                if widgets::button_enabled(ui, "‹", page > 0).clicked() {
                    navigate = Some(-1);
                }
                widgets::caption(ui, &format!("{} / {}", page + 1, pages.len()));
                if widgets::button_enabled(ui, "›", page + 1 < pages.len()).clicked() {
                    navigate = Some(1);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::caption(ui, "A4 · pré-visualização");
                });
            });
            ui.add_space(8.0);
            let width = ui.available_width().min(430.0);
            let height = width * 297.0 / 210.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
            draw_page(ui.painter(), rect, pages[page], window);
        },
    );
    if shown.closed {
        window.docproc_preview = false;
    }
    if let Some(direction) = navigate {
        let next = (page as isize + direction).clamp(0, pages.len() as isize - 1) as usize;
        window.docproc_preview_page = next;
    }
}

/// A row action: a small square drawn from the theme, not the platform button.
fn row_button(ui: &mut Ui, glyph: &str) -> bool {
    let palette = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
    let hot = response.hovered();
    ui.painter()
        .rect_filled(rect, 6.0, if hot { palette.surface_3 } else { palette.surface });
    ui.painter().rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, if hot { palette.accent } else { palette.border }),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(11.0),
        if hot { palette.accent } else { palette.text_2 },
    );
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

/// The last component of a path, for a row.
fn file_name(value: &str) -> String {
    std::path::Path::new(value)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(value)
        .to_owned()
}
