use crate::docx_processor::{ConversionResult, convert_docx_bytes};
use crate::fonts::{FAMILY_BOLD, FAMILY_MEDIUM, install_system_fonts};
use crate::rules::EskdRules;
use crate::theme;
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontFamily, FontId, Frame,
    Layout, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");

#[derive(Clone)]
struct SelectedFile {
    path: PathBuf,
    name: String,
    size_bytes: u64,
}

enum ProcessState {
    Idle,
    Processing,
    Done {
        result: ConversionResult,
        saved_path: Option<PathBuf>,
    },
    Error(String),
}

pub struct EskdesherApp {
    rules: EskdRules,
    selected: Option<SelectedFile>,
    state: ProcessState,
    worker_rx: Option<Receiver<Result<ConversionResult, String>>>,
    icon_texture: Option<TextureHandle>,
    status_note: Option<String>,
}

impl EskdesherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_system_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(theme::build_visuals());

        let image = ColorImage::from_rgba_unmultiplied([64, 64], APP_ICON_RGBA);
        let icon_texture = Some(cc.egui_ctx.load_texture(
            "app_icon",
            image,
            TextureOptions::LINEAR,
        ));

        let mut app = Self {
            rules: EskdRules::default(),
            selected: None,
            state: ProcessState::Idle,
            worker_rx: None,
            icon_texture,
            status_note: None,
        };

        if let Some(path_str) = std::env::args().nth(1) {
            let path = PathBuf::from(path_str);
            if path.is_file() {
                app.select_path(path);
            }
        }

        app
    }

    fn select_path(&mut self, path: PathBuf) {
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("docx"))
            .unwrap_or(false);

        if !ext_ok {
            self.selected = None;
            self.state = ProcessState::Error(
                "Поддерживаются только документы Microsoft Word (.docx)".to_string(),
            );
            self.status_note = None;
            return;
        }

        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document.docx")
            .to_string();

        self.selected = Some(SelectedFile {
            path,
            name,
            size_bytes,
        });
        self.state = ProcessState::Idle;
        self.worker_rx = None;
        self.status_note = None;
    }

    fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Выберите документ Word (.docx)")
            .add_filter("Документ Word", &["docx"])
            .pick_file()
        {
            self.select_path(path);
        }
    }

    fn start_conversion(&mut self, ctx: &egui::Context) {
        let Some(selected) = self.selected.clone() else {
            return;
        };

        let rules = self.rules.clone();
        let (tx, rx) = channel();
        let repaint_ctx = ctx.clone();

        self.state = ProcessState::Processing;
        self.status_note = None;
        self.worker_rx = Some(rx);

        thread::spawn(move || {
            let outcome = std::fs::read(&selected.path)
                .map_err(|err| format!("Не удалось прочитать файл: {err}"))
                .and_then(|bytes| convert_docx_bytes(&bytes, &rules));
            let _ = tx.send(outcome);
            repaint_ctx.request_repaint();
        });
    }

    fn poll_worker(&mut self) {
        let Some(rx) = self.worker_rx.as_ref() else {
            return;
        };

        match rx.try_recv() {
            Ok(Ok(result)) => {
                self.state = ProcessState::Done {
                    result,
                    saved_path: None,
                };
                self.worker_rx = None;
            }
            Ok(Err(message)) => {
                self.state = ProcessState::Error(message);
                self.worker_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.state = ProcessState::Error("Преобразование прервано".to_string());
                self.worker_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn save_converted_file(&mut self) {
        let suggested = self
            .selected
            .as_ref()
            .map(|f| suggested_output_name(&f.path))
            .unwrap_or_else(|| "document_ЕСКД.docx".to_string());

        let initial_dir = self
            .selected
            .as_ref()
            .and_then(|f| f.path.parent().map(Path::to_path_buf));

        let mut dialog = rfd::FileDialog::new()
            .set_title("Сохранить готовый документ")
            .set_file_name(&suggested)
            .add_filter("Документ Word", &["docx"]);

        if let Some(dir) = initial_dir {
            dialog = dialog.set_directory(dir);
        }

        let Some(target_path) = dialog.save_file() else {
            return;
        };

        if let ProcessState::Done { result, saved_path } = &mut self.state {
            match std::fs::write(&target_path, &result.output_bytes) {
                Ok(()) => {
                    let display = target_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("файл")
                        .to_string();
                    *saved_path = Some(target_path);
                    self.status_note = Some(format!("Сохранено: {display}"));
                }
                Err(err) => {
                    self.state = ProcessState::Error(format!("Ошибка сохранения файла: {err}"));
                }
            }
        }
    }

    fn reset(&mut self) {
        self.selected = None;
        self.state = ProcessState::Idle;
        self.worker_rx = None;
        self.status_note = None;
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) -> bool {
        let (is_hovering, dropped) = ctx.input(|input| {
            let hovering = !input.raw.hovered_files.is_empty();
            let dropped_paths: Vec<PathBuf> = input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect();
            (hovering, dropped_paths)
        });

        if let Some(first_path) = dropped.into_iter().next() {
            self.select_path(first_path);
        }

        is_hovering
    }

    fn render_header(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(tex) = &self.icon_texture {
                ui.image((tex.id(), Vec2::splat(40.0)));
                ui.add_space(4.0);
            }

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("ЕСКДЕШЕР")
                        .font(FontId::new(19.0, FontFamily::Name(FAMILY_BOLD.into())))
                        .color(theme::TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("Форматирование .docx по правилам ЕСКД")
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pill_font = FontId::new(11.0, FontFamily::Name(FAMILY_MEDIUM.into()));
                let pill_text = "Офлайн";
                let text_galley =
                    ui.painter()
                        .layout_no_wrap(pill_text.to_owned(), pill_font, theme::SUCCESS_TEXT);
                let pill_w = 10.0 + 7.0 + 5.0 + text_galley.size().x + 10.0;
                let pill_h = 24.0;
                let (pill_rect, _) =
                    ui.allocate_exact_size(Vec2::new(pill_w, pill_h), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(pill_rect, CornerRadius::same(12), theme::SUCCESS_BG);
                painter.rect_stroke(
                    pill_rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0, theme::SUCCESS_BORDER),
                    StrokeKind::Inside,
                );
                let dot_center = Pos2::new(pill_rect.left() + 13.5, pill_rect.center().y);
                painter.circle_filled(dot_center, 3.2, theme::SUCCESS_DOT);
                let text_pos = Pos2::new(
                    pill_rect.left() + 22.0,
                    pill_rect.center().y - text_galley.size().y * 0.5,
                );
                painter.galley(text_pos, text_galley, theme::SUCCESS_TEXT);
            });
        });
    }

    fn render_drop_zone(&mut self, ui: &mut egui::Ui, is_hovering_file: bool) {
        let width = ui.available_width();

        if let Some(selected) = self.selected.clone() {
            let mut replace_clicked = false;
            let mut remove_clicked = false;

            Frame::new()
                .fill(theme::SURFACE)
                .stroke(Stroke::new(
                    1.0,
                    if is_hovering_file {
                        theme::ACCENT
                    } else {
                        theme::BORDER
                    },
                ))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(16, 16))
                .shadow(theme::subtle_shadow())
                .show(ui, |ui| {
                    let inner_w = width - 34.0;
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::new(42.0, 46.0), Sense::hover());
                        draw_doc_badge(ui.painter(), icon_rect, "DOCX");
                        ui.add_space(6.0);

                        let controls_w = if matches!(self.state, ProcessState::Processing) {
                            0.0
                        } else {
                            110.0
                        };
                        let name_w = (inner_w - 56.0 - controls_w).max(60.0);

                        ui.allocate_ui_with_layout(
                            Vec2::new(name_w, 42.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.add_space(4.0);
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&selected.name)
                                            .font(FontId::new(
                                                13.5,
                                                FontFamily::Name(FAMILY_MEDIUM.into()),
                                            ))
                                            .color(theme::TEXT_PRIMARY),
                                    )
                                    .truncate(),
                                );
                                ui.label(
                                    RichText::new(format_file_size(selected.size_bytes))
                                        .size(11.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            },
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !matches!(self.state, ProcessState::Processing) {
                                let close_btn = ui.add(
                                    egui::Button::new(
                                        RichText::new("×")
                                            .size(16.0)
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::splat(28.0))
                                    .corner_radius(CornerRadius::same(8)),
                                );
                                if close_btn.on_hover_text("Убрать файл").clicked() {
                                    remove_clicked = true;
                                }
                                let change_btn = ui.add(
                                    egui::Button::new(
                                        RichText::new("Заменить")
                                            .size(11.5)
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .fill(theme::CHIP_BG)
                                    .stroke(Stroke::NONE)
                                    .min_size(Vec2::new(68.0, 26.0))
                                    .corner_radius(CornerRadius::same(8)),
                                );
                                if change_btn.clicked() {
                                    replace_clicked = true;
                                }
                            }
                        });
                    });
                });

            if remove_clicked {
                self.reset();
            } else if replace_clicked {
                self.open_file_dialog();
            }
            return;
        }

        let zone_height = 148.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, zone_height), Sense::click());
        let hovered = response.hovered() || is_hovering_file;

        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let bg = if hovered {
            theme::DROP_BG_HOVER
        } else {
            theme::DROP_BG
        };
        let border_color = if is_hovering_file {
            theme::ACCENT
        } else if hovered {
            Color32::from_rgb(96, 165, 250)
        } else {
            theme::BORDER_STRONG
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(16), bg);
        draw_dashed_rounded_rect(
            painter,
            rect.shrink(1.0),
            16.0,
            if is_hovering_file { 2.0 } else { 1.4 },
            border_color,
        );

        let center_x = rect.center().x;
        let icon_center = Pos2::new(center_x, rect.top() + 50.0);
        draw_upload_icon(painter, icon_center, if hovered { theme::ACCENT } else { theme::TEXT_SECONDARY });

        let title = if is_hovering_file {
            "Отпустите файл .docx"
        } else {
            "Перетащите документ .docx сюда"
        };
        painter.text(
            Pos2::new(center_x, rect.top() + 92.0),
            Align2::CENTER_CENTER,
            title,
            FontId::new(14.0, FontFamily::Name(FAMILY_MEDIUM.into())),
            if hovered {
                theme::ACCENT_PRESSED
            } else {
                theme::TEXT_PRIMARY
            },
        );
        painter.text(
            Pos2::new(center_x, rect.top() + 114.0),
            Align2::CENTER_CENTER,
            "или нажмите, чтобы выбрать файл на компьютере",
            FontId::new(11.8, FontFamily::Proportional),
            theme::TEXT_SECONDARY,
        );

        if response.clicked() {
            self.open_file_dialog();
        }
    }

    fn render_rules_card(&self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        Frame::new()
            .fill(theme::SURFACE)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(theme::card_margin())
            .show(ui, |ui| {
                ui.set_width(width - 34.0);
                ui.spacing_mut().item_spacing.y = 9.0;

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Правила ЕСКД")
                            .font(FontId::new(12.5, FontFamily::Name(FAMILY_MEDIUM.into())))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Базовый профиль")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });

                let chips = self.rules.summary_chips();
                draw_wrapped_chips(ui, &chips, width - 34.0);
            });
    }

    fn render_action_area(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();

        match &self.state {
            ProcessState::Idle => {
                let enabled = self.selected.is_some();
                if add_primary_button(ui, "Преобразовать", Vec2::new(width, 44.0), enabled).clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_conversion(&ctx);
                }
            }
            ProcessState::Processing => {
                ui.add_enabled(
                    false,
                    egui::Button::new(
                        RichText::new("Преобразование...")
                            .font(FontId::new(14.0, FontFamily::Name(FAMILY_MEDIUM.into())))
                            .color(theme::TEXT_SECONDARY),
                    )
                    .fill(theme::DISABLED_BG)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(12))
                    .min_size(Vec2::new(width, 44.0)),
                );
            }
            ProcessState::Done { result, saved_path } => {
                let stats = result.stats.clone();
                let already_saved = saved_path.is_some();
                let mut do_save = false;
                let mut do_reset = false;

                Frame::new()
                    .fill(theme::SUCCESS_BG)
                    .stroke(Stroke::new(1.0, theme::SUCCESS_BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            let (chk_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            draw_check_icon(ui.painter(), chk_rect, theme::SUCCESS_DOT);
                            ui.label(
                                RichText::new(format!("Готово за {} мс", stats.elapsed_ms))
                                    .font(FontId::new(
                                        13.0,
                                        FontFamily::Name(FAMILY_MEDIUM.into()),
                                    ))
                                    .color(theme::SUCCESS_TEXT),
                            );
                        });

                        let mut details = format!(
                            "Абзацев: {}  ·  Рисунков: {}",
                            stats.paragraphs_formatted, stats.figures_found
                        );
                        if stats.captions_normalized > 0 {
                            details.push_str(&format!("  ·  Подписей: {}", stats.captions_normalized));
                        }
                        ui.label(RichText::new(details).size(11.6).color(theme::SUCCESS_TEXT));

                        if stats.captions_inserted > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "Добавлено подписей-шаблонов: {} — проверьте названия в Word",
                                    stats.captions_inserted
                                ))
                                .size(11.2)
                                .color(Color32::from_rgb(4, 120, 87)),
                            );
                        }
                        if let Some(note) = &self.status_note {
                            ui.label(
                                RichText::new(note)
                                    .font(FontId::new(
                                        11.3,
                                        FontFamily::Name(FAMILY_MEDIUM.into()),
                                    ))
                                    .color(theme::SUCCESS_TEXT),
                            );
                        }
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let save_width = (width - 8.0) * 0.65;
                    let reset_width = width - 8.0 - save_width;

                    let save_label = if already_saved {
                        "Сохранить копию"
                    } else {
                        "Сохранить файл"
                    };
                    if add_primary_button(ui, save_label, Vec2::new(save_width, 42.0), true)
                        .clicked()
                    {
                        do_save = true;
                    }

                    let reset_btn = ui.add(
                        egui::Button::new(
                            RichText::new("Ещё файл")
                                .font(FontId::new(13.0, FontFamily::Name(FAMILY_MEDIUM.into())))
                                .color(theme::TEXT_SECONDARY),
                        )
                        .fill(theme::SURFACE)
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(CornerRadius::same(12))
                        .min_size(Vec2::new(reset_width, 42.0)),
                    );
                    if reset_btn.clicked() {
                        do_reset = true;
                    }
                });

                if do_save {
                    self.save_converted_file();
                } else if do_reset {
                    self.reset();
                }
            }
            ProcessState::Error(message) => {
                let msg = message.clone();
                let mut retry_pick = false;

                Frame::new()
                    .fill(theme::ERROR_BG)
                    .stroke(Stroke::new(1.0, theme::ERROR_BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        ui.label(
                            RichText::new(msg)
                                .size(12.0)
                                .color(theme::ERROR_TEXT),
                        );
                    });

                ui.add_space(10.0);
                if add_primary_button(
                    ui,
                    "Выбрать другой файл",
                    Vec2::new(width, 42.0),
                    true,
                )
                .clicked()
                {
                    retry_pick = true;
                }
                if retry_pick {
                    self.open_file_dialog();
                }
            }
        }
    }
}

impl eframe::App for EskdesherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_worker();
        let ctx = ui.ctx().clone();
        let is_hovering_file = self.handle_dropped_files(&ctx);

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(Margin::symmetric(22, 20)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                self.render_header(ui);
                ui.add_space(20.0);

                self.render_drop_zone(ui, is_hovering_file);
                ui.add_space(14.0);

                self.render_rules_card(ui);
                ui.add_space(16.0);

                self.render_action_area(ui);

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.label(
                        RichText::new("100% локально · v0.1.0")
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                });
            });
    }
}

fn suggested_output_name(input_path: &Path) -> String {
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    format!("{stem}_ЕСКД.docx")
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} Б")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} МБ", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn draw_dashed_rounded_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    stroke_width: f32,
    color: Color32,
) {
    let stroke = Stroke::new(stroke_width, color);
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut points: Vec<Pos2> = Vec::with_capacity(96);

    let arc_steps = 10usize;
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -std::f32::consts::FRAC_PI_2, 0.0),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0, std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI, std::f32::consts::FRAC_PI_2 * 3.0),
    ];

    for (center, start_a, end_a) in corners {
        for i in 0..=arc_steps {
            let a = start_a + (end_a - start_a) * (i as f32 / arc_steps as f32);
            points.push(Pos2::new(center.x + r * a.cos(), center.y + r * a.sin()));
        }
    }

    let mut dense: Vec<Pos2> = Vec::new();
    let step = 2.0f32;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        let seg_len = (b - a).length();
        let n = (seg_len / step).ceil().max(1.0) as usize;
        for k in 0..n {
            dense.push(a + (b - a) * (k as f32 / n as f32));
        }
    }

    let dash = 7.0f32;
    let gap = 5.0f32;
    let period = dash + gap;
    let mut dist = 0.0f32;
    let mut run: Vec<Pos2> = Vec::new();

    for i in 0..dense.len() {
        let p = dense[i];
        let next = dense[(i + 1) % dense.len()];
        let in_dash = (dist % period) < dash;
        if in_dash {
            run.push(p);
        } else if run.len() >= 2 {
            painter.add(Shape::line(std::mem::take(&mut run), stroke));
        } else {
            run.clear();
        }
        dist += (next - p).length();
    }
    if run.len() >= 2 {
        painter.add(Shape::line(run, stroke));
    }
}

fn draw_upload_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let badge_rect = Rect::from_center_size(center, Vec2::splat(44.0));
    painter.rect_filled(badge_rect, CornerRadius::same(12), theme::ACCENT_SOFT);
    painter.rect_stroke(
        badge_rect,
        CornerRadius::same(12),
        Stroke::new(1.0, theme::ACCENT_BORDER),
        StrokeKind::Inside,
    );

    let stroke = Stroke::new(2.0, color);
    let tray_y = center.y + 8.0;
    let tray = vec![
        Pos2::new(center.x - 9.0, tray_y - 3.0),
        Pos2::new(center.x - 9.0, tray_y + 1.0),
        Pos2::new(center.x + 9.0, tray_y + 1.0),
        Pos2::new(center.x + 9.0, tray_y - 3.0),
    ];
    painter.add(Shape::line(tray, stroke));
    painter.line_segment(
        [Pos2::new(center.x, center.y + 4.0), Pos2::new(center.x, center.y - 9.0)],
        stroke,
    );
    let head = vec![
        Pos2::new(center.x - 5.0, center.y - 4.0),
        Pos2::new(center.x, center.y - 9.5),
        Pos2::new(center.x + 5.0, center.y - 4.0),
    ];
    painter.add(Shape::line(head, stroke));
}

fn draw_doc_badge(painter: &egui::Painter, rect: Rect, label: &str) {
    painter.rect_filled(rect, CornerRadius::same(8), theme::ACCENT_SOFT);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, theme::ACCENT_BORDER),
        StrokeKind::Inside,
    );
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 5.0, rect.center().y + 3.0),
        Pos2::new(rect.right() - 5.0, rect.bottom() - 7.0),
    );
    painter.rect_filled(bar_rect, CornerRadius::same(4), theme::ACCENT);
    painter.text(
        bar_rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(8.5, FontFamily::Name(FAMILY_BOLD.into())),
        Color32::WHITE,
    );
    let line_stroke = Stroke::new(1.6, Color32::from_rgb(147, 197, 253));
    for i in 0..3 {
        let y = rect.top() + 9.0 + i as f32 * 5.0;
        let right = if i == 2 { rect.right() - 13.0 } else { rect.right() - 8.0 };
        painter.line_segment([Pos2::new(rect.left() + 8.0, y), Pos2::new(right, y)], line_stroke);
    }
}

fn add_primary_button(
    ui: &mut egui::Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if !enabled {
        theme::DISABLED_BG
    } else if response.is_pointer_button_down_on() {
        theme::ACCENT_PRESSED
    } else if response.hovered() {
        theme::ACCENT_HOVER
    } else {
        theme::ACCENT
    };
    let text_color = if enabled {
        Color32::WHITE
    } else {
        theme::DISABLED_TEXT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.8, FontFamily::Name(FAMILY_MEDIUM.into())),
        text_color,
    );
    response
}

fn draw_wrapped_chips(ui: &mut egui::Ui, chips: &[String], max_width: f32) {
    let font_id = FontId::new(11.4, FontFamily::Proportional);
    let pad_x = 10.0;
    let chip_h = 26.0;
    let gap_x = 6.0;
    let gap_y = 6.0;

    let mut rows: Vec<Vec<(std::sync::Arc<egui::Galley>, f32)>> = Vec::new();
    let mut current_row: Vec<(std::sync::Arc<egui::Galley>, f32)> = Vec::new();
    let mut current_x = 0.0f32;

    for text in chips {
        let galley = ui
            .painter()
            .layout_no_wrap(text.clone(), font_id.clone(), theme::CHIP_TEXT);
        let chip_w = galley.size().x + pad_x * 2.0;
        let needed = if current_row.is_empty() {
            chip_w
        } else {
            current_x + gap_x + chip_w
        };
        if !current_row.is_empty() && needed > max_width {
            rows.push(std::mem::take(&mut current_row));
            current_x = 0.0;
        }
        if !current_row.is_empty() {
            current_x += gap_x;
        }
        current_x += chip_w;
        current_row.push((galley, chip_w));
    }
    if !current_row.is_empty() {
        rows.push(current_row);
    }

    let total_h = rows.len() as f32 * chip_h + (rows.len().saturating_sub(1)) as f32 * gap_y;
    let (area_rect, _) = ui.allocate_exact_size(Vec2::new(max_width, total_h), Sense::hover());
    let painter = ui.painter();

    let mut y = area_rect.top();
    for row in rows {
        let mut x = area_rect.left();
        for (galley, chip_w) in row {
            let chip_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(chip_w, chip_h));
            painter.rect_filled(chip_rect, CornerRadius::same(8), theme::CHIP_BG);
            let text_pos = Pos2::new(
                chip_rect.left() + pad_x,
                chip_rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(text_pos, galley, theme::CHIP_TEXT);
            x += chip_w + gap_x;
        }
        y += chip_h + gap_y;
    }
}

fn draw_check_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.circle_filled(rect.center(), 7.5, color);
    let pts = vec![
        Pos2::new(rect.center().x - 3.3, rect.center().y + 0.2),
        Pos2::new(rect.center().x - 0.8, rect.center().y + 2.8),
        Pos2::new(rect.center().x + 3.6, rect.center().y - 2.3),
    ];
    painter.add(Shape::line(pts, Stroke::new(1.9, Color32::WHITE)));
}
