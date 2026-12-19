use crate::docx_processor::{ConversionResult, convert_docx_bytes};
use crate::fonts::{FAMILY_BOLD, FAMILY_MEDIUM, install_system_fonts};
use crate::rules::EskdRules;
use crate::theme::{Palette, ThemeMode, detect_system_theme};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontFamily, FontId, Frame,
    Key, Layout, Margin, Modifiers, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Vec2,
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
    palette: Palette,
    rules_expanded: bool,
    selected: Option<SelectedFile>,
    state: ProcessState,
    worker_rx: Option<Receiver<Result<ConversionResult, String>>>,
    icon_texture: Option<TextureHandle>,
    status_note: Option<String>,
}

impl EskdesherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_system_fonts(&cc.egui_ctx);

        let args: Vec<String> = std::env::args().collect();
        let initial_mode = if args.iter().any(|a| a == "--dark") {
            ThemeMode::Dark
        } else if args.iter().any(|a| a == "--light") {
            ThemeMode::Light
        } else {
            detect_system_theme()
        };
        let palette = Palette::for_mode(initial_mode);
        cc.egui_ctx.set_visuals(palette.visuals());

        let image = ColorImage::from_rgba_unmultiplied([64, 64], APP_ICON_RGBA);
        let icon_texture =
            Some(cc.egui_ctx.load_texture("app_icon", image, TextureOptions::LINEAR));

        let mut app = Self {
            rules: EskdRules::default(),
            palette,
            rules_expanded: args.iter().any(|a| a == "--settings"),
            selected: None,
            state: ProcessState::Idle,
            worker_rx: None,
            icon_texture,
            status_note: None,
        };

        if let Some(arg_path) = args.iter().skip(1).find(|a| !a.starts_with("--")) {
            let path = PathBuf::from(arg_path);
            if path.is_file() {
                app.select_path(path);
            }
        }

        app
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        let next = match self.palette.mode {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        };
        self.palette = Palette::for_mode(next);
        ctx.set_visuals(self.palette.visuals());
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

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (open_key, save_key, enter_key) = ctx.input(|input| {
            let open = input.key_pressed(Key::O)
                && input.modifiers.matches_logically(Modifiers::COMMAND);
            let save = input.key_pressed(Key::S)
                && input.modifiers.matches_logically(Modifiers::COMMAND);
            let enter = input.key_pressed(Key::Enter);
            (open, save, enter)
        });

        if open_key && !matches!(self.state, ProcessState::Processing) {
            self.open_file_dialog();
        } else if save_key && matches!(self.state, ProcessState::Done { .. }) {
            self.save_converted_file();
        } else if enter_key && matches!(self.state, ProcessState::Idle) && self.selected.is_some() {
            self.start_conversion(ctx);
        }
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

    fn render_header(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let mut toggle_theme = false;

        ui.horizontal(|ui| {
            if let Some(tex) = &self.icon_texture {
                ui.image((tex.id(), Vec2::splat(34.0)));
                ui.add_space(6.0);
            }

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new("ЕСКДЕШЕР")
                            .font(FontId::new(16.5, FontFamily::Name(FAMILY_BOLD.into())))
                            .color(p.text_primary),
                    );
                    let ver_font = FontId::new(10.0, FontFamily::Name(FAMILY_MEDIUM.into()));
                    let ver_galley = ui
                        .painter()
                        .layout_no_wrap("0.2".to_owned(), ver_font, p.text_muted);
                    let (vr, _) = ui.allocate_exact_size(
                        Vec2::new(ver_galley.size().x + 10.0, 17.0),
                        Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(vr, CornerRadius::same(6), p.surface_alt);
                    ui.painter().galley(
                        Pos2::new(
                            vr.center().x - ver_galley.size().x * 0.5,
                            vr.center().y - ver_galley.size().y * 0.5,
                        ),
                        ver_galley,
                        p.text_muted,
                    );
                });
                ui.label(
                    RichText::new("Офлайн-форматтер .docx")
                        .size(11.5)
                        .color(p.text_secondary),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let theme_resp = add_icon_button(ui, &p, Vec2::splat(32.0), "Сменить тему");
                let icon_center = theme_resp.rect.center();
                match p.mode {
                    ThemeMode::Light => draw_moon_icon(ui.painter(), icon_center, p.text_secondary),
                    ThemeMode::Dark => draw_sun_icon(ui.painter(), icon_center, p.text_secondary),
                }
                if theme_resp.clicked() {
                    toggle_theme = true;
                }

                ui.add_space(6.0);
                let (dot_rect, dot_resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 4.2, p.success_dot.gamma_multiply(0.22));
                ui.painter().circle_filled(dot_rect.center(), 3.0, p.success_dot);
                dot_resp.on_hover_text("Работает полностью локально, без интернета");
            });
        });

        if toggle_theme {
            let ctx = ui.ctx().clone();
            self.toggle_theme(&ctx);
        }
    }

    fn render_drop_zone(&mut self, ui: &mut egui::Ui, is_hovering_file: bool) {
        let p = self.palette;
        let width = ui.available_width();

        if let Some(selected) = self.selected.clone() {
            let mut replace_clicked = false;
            let mut remove_clicked = false;

            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(
                    1.0,
                    if is_hovering_file { p.accent } else { p.border },
                ))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(14, 14))
                .shadow(p.card_shadow())
                .show(ui, |ui| {
                    let inner_w = width - 30.0;
                    ui.set_width(inner_w);
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::new(40.0, 44.0), Sense::hover());
                        draw_doc_badge(ui.painter(), icon_rect, &p, "DOCX");
                        ui.add_space(6.0);

                        let controls_w = if matches!(self.state, ProcessState::Processing) {
                            0.0
                        } else {
                            68.0
                        };
                        let name_w = (inner_w - 52.0 - controls_w).max(60.0);

                        ui.allocate_ui_with_layout(
                            Vec2::new(name_w, 40.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.add_space(3.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&selected.name)
                                            .font(FontId::new(
                                                13.2,
                                                FontFamily::Name(FAMILY_MEDIUM.into()),
                                            ))
                                            .color(p.text_primary),
                                    )
                                    .truncate(),
                                );
                                ui.label(
                                    RichText::new(format_file_size(selected.size_bytes))
                                        .size(11.3)
                                        .color(p.text_secondary),
                                );
                            },
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !matches!(self.state, ProcessState::Processing) {
                                let clear_resp =
                                    add_icon_button(ui, &p, Vec2::splat(30.0), "Убрать файл");
                                draw_close_icon(
                                    ui.painter(),
                                    clear_resp.rect.center(),
                                    p.text_secondary,
                                );
                                if clear_resp.clicked() {
                                    remove_clicked = true;
                                }
                                ui.add_space(2.0);
                                let replace_resp =
                                    add_icon_button(ui, &p, Vec2::splat(30.0), "Выбрать другой");
                                draw_replace_icon(
                                    ui.painter(),
                                    replace_resp.rect.center(),
                                    p.text_secondary,
                                );
                                if replace_resp.clicked() {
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

        let zone_height = 152.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, zone_height), Sense::click());
        let hovered = response.hovered() || is_hovering_file;
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let bg = if is_hovering_file {
            p.drop_hover
        } else {
            p.surface
        };
        let border_color = if is_hovering_file {
            p.accent
        } else if hovered {
            p.border_hover
        } else {
            p.border
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(18), bg);
        if is_hovering_file || hovered {
            painter.rect_stroke(
                rect,
                CornerRadius::same(18),
                Stroke::new(if is_hovering_file { 1.6 } else { 1.2 }, border_color),
                StrokeKind::Inside,
            );
        } else {
            draw_dashed_rounded_rect(painter, rect.shrink(1.0), 17.0, 1.3, border_color);
        }

        let cx = rect.center().x;
        draw_upload_icon(
            painter,
            Pos2::new(cx, rect.top() + 52.0),
            &p,
            hovered,
        );
        painter.text(
            Pos2::new(cx, rect.top() + 97.0),
            Align2::CENTER_CENTER,
            if is_hovering_file {
                "Отпустите файл"
            } else {
                "Перетащите .docx сюда"
            },
            FontId::new(14.5, FontFamily::Name(FAMILY_MEDIUM.into())),
            p.text_primary,
        );
        painter.text(
            Pos2::new(cx, rect.top() + 119.0),
            Align2::CENTER_CENTER,
            "или нажмите, чтобы выбрать на компьютере",
            FontId::new(11.8, FontFamily::Proportional),
            p.text_secondary,
        );

        if response.clicked() {
            self.open_file_dialog();
        }
    }

    fn render_rules_card(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let width = ui.available_width();
        let mut toggle_expand = false;

        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(15, 12))
            .show(ui, |ui| {
                let inner_w = width - 32.0;
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 0.0;

                let (hdr_rect, hdr_resp) =
                    ui.allocate_exact_size(Vec2::new(inner_w, 22.0), Sense::click());
                if hdr_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let hp = ui.painter();
                hp.text(
                    Pos2::new(hdr_rect.left(), hdr_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Правила ЕСКД",
                    FontId::new(12.3, FontFamily::Name(FAMILY_MEDIUM.into())),
                    p.text_primary,
                );
                let action_label = if self.rules_expanded {
                    "Свернуть"
                } else {
                    "Настроить"
                };
                hp.text(
                    Pos2::new(hdr_rect.right() - 14.0, hdr_rect.center().y),
                    Align2::RIGHT_CENTER,
                    action_label,
                    FontId::new(11.2, FontFamily::Proportional),
                    if hdr_resp.hovered() {
                        p.accent
                    } else {
                        p.text_muted
                    },
                );
                draw_chevron(
                    hp,
                    Pos2::new(hdr_rect.right() - 5.0, hdr_rect.center().y),
                    if hdr_resp.hovered() {
                        p.accent
                    } else {
                        p.text_muted
                    },
                    self.rules_expanded,
                );
                if hdr_resp.clicked() {
                    toggle_expand = true;
                }

                ui.add_space(6.0);
                if !self.rules_expanded {
                    ui.label(
                        RichText::new(self.rules.compact_summary())
                            .size(11.3)
                            .color(p.text_secondary),
                    );
                } else {
                    let line_rect = ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover()).0;
                    ui.painter().line_segment(
                        [line_rect.left_center(), line_rect.right_center()],
                        Stroke::new(1.0, p.divider),
                    );
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 8.0;

                    render_toggle_row(
                        ui,
                        inner_w,
                        &p,
                        "Поля страницы (A4)",
                        "лево 2 · право 1,5 · верх/низ 2 см",
                        &mut self.rules.apply_page_margins,
                    );
                    render_toggle_row(
                        ui,
                        inner_w,
                        &p,
                        "Рисунки и подписи",
                        "по центру, Рисунок N - Подпись",
                        &mut self.rules.format_figures,
                    );
                    render_toggle_row(
                        ui,
                        inner_w,
                        &p,
                        "Таблицы и подписи",
                        "сверху слева, Таблица N - Название",
                        &mut self.rules.table_captions,
                    );
                    render_toggle_row(
                        ui,
                        inner_w,
                        &p,
                        "Заголовки разделов",
                        "без точки в конце, не отрывать от текста",
                        &mut self.rules.format_headings,
                    );
                }
            });

        if toggle_expand {
            self.rules_expanded = !self.rules_expanded;
        }
    }

    fn render_action_area(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let width = ui.available_width();

        match &self.state {
            ProcessState::Idle => {
                let enabled = self.selected.is_some();
                if add_primary_button(ui, &p, "Преобразовать", Vec2::new(width, 44.0), enabled)
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_conversion(&ctx);
                }
            }
            ProcessState::Processing => {
                add_primary_button(ui, &p, "Преобразование...", Vec2::new(width, 44.0), false);
            }
            ProcessState::Done { result, saved_path } => {
                let stats = result.stats.clone();
                let saved_clone = saved_path.clone();
                let mut do_save = false;
                let mut do_open_folder = false;
                let mut do_reset = false;

                Frame::new()
                    .fill(p.success_bg)
                    .stroke(Stroke::new(1.0, p.success_border))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        let inner_w = width - 30.0;
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        ui.horizontal(|ui| {
                            let (chk_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            draw_check_icon(ui.painter(), chk_rect, p.success_dot);
                            ui.label(
                                RichText::new("Документ готов")
                                    .font(FontId::new(
                                        13.0,
                                        FontFamily::Name(FAMILY_MEDIUM.into()),
                                    ))
                                    .color(p.success_fg),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} мс", stats.elapsed_ms))
                                        .size(11.0)
                                        .color(p.success_fg),
                                );
                            });
                        });

                        let col_w = inner_w / 4.0;
                        let metrics = [
                            ("Абзацы", stats.paragraphs_formatted),
                            ("Рисунки", stats.figures_found),
                            ("Таблицы", stats.tables_found),
                            ("Заголовки", stats.headings_formatted),
                        ];
                        let (mrow, _) =
                            ui.allocate_exact_size(Vec2::new(inner_w, 34.0), Sense::hover());
                        let mp = ui.painter();
                        for (idx, (label, val)) in metrics.iter().enumerate() {
                            let cx = mrow.left() + col_w * idx as f32 + col_w * 0.5;
                            mp.text(
                                Pos2::new(cx, mrow.top() + 10.0),
                                Align2::CENTER_CENTER,
                                val.to_string(),
                                FontId::new(15.0, FontFamily::Name(FAMILY_BOLD.into())),
                                p.success_fg,
                            );
                            mp.text(
                                Pos2::new(cx, mrow.top() + 26.0),
                                Align2::CENTER_CENTER,
                                *label,
                                FontId::new(10.5, FontFamily::Proportional),
                                p.success_fg.gamma_multiply(0.8),
                            );
                        }

                        if stats.captions_inserted > 0 || stats.table_captions_inserted > 0 {
                            let mut parts = Vec::new();
                            if stats.captions_inserted > 0 {
                                parts.push(format!("рис. {}", stats.captions_inserted));
                            }
                            if stats.table_captions_inserted > 0 {
                                parts.push(format!("табл. {}", stats.table_captions_inserted));
                            }
                            ui.label(
                                RichText::new(format!(
                                    "Вставлены шаблоны подписей ({}) — проверьте названия в Word",
                                    parts.join(", ")
                                ))
                                .size(11.0)
                                .color(p.warn_fg),
                            );
                        }
                        if let Some(note) = &self.status_note {
                            ui.label(
                                RichText::new(note)
                                    .font(FontId::new(
                                        11.2,
                                        FontFamily::Name(FAMILY_MEDIUM.into()),
                                    ))
                                    .color(p.success_fg),
                            );
                        }
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if saved_clone.is_some() {
                        let w1 = (width - 16.0) * 0.44;
                        let w2 = (width - 16.0) * 0.34;
                        let w3 = width - 16.0 - w1 - w2;
                        if add_primary_button(ui, &p, "Сохранить ещё", Vec2::new(w1, 42.0), true)
                            .clicked()
                        {
                            do_save = true;
                        }
                        if add_secondary_button(ui, &p, "Папка", Vec2::new(w2, 42.0)).clicked() {
                            do_open_folder = true;
                        }
                        if add_secondary_button(ui, &p, "Новый", Vec2::new(w3, 42.0)).clicked() {
                            do_reset = true;
                        }
                    } else {
                        let w1 = (width - 8.0) * 0.66;
                        let w2 = width - 8.0 - w1;
                        if add_primary_button(ui, &p, "Сохранить файл", Vec2::new(w1, 42.0), true)
                            .clicked()
                        {
                            do_save = true;
                        }
                        if add_secondary_button(ui, &p, "Ещё файл", Vec2::new(w2, 42.0)).clicked() {
                            do_reset = true;
                        }
                    }
                });

                if do_save {
                    self.save_converted_file();
                } else if do_open_folder {
                    if let Some(path) = saved_clone {
                        reveal_in_explorer(&path);
                    }
                } else if do_reset {
                    self.reset();
                }
            }
            ProcessState::Error(message) => {
                let msg = message.clone();
                let mut retry_pick = false;

                Frame::new()
                    .fill(p.error_bg)
                    .stroke(Stroke::new(1.0, p.error_border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(width - 30.0);
                        ui.label(RichText::new(msg).size(12.0).color(p.error_fg));
                    });

                ui.add_space(10.0);
                if add_primary_button(
                    ui,
                    &p,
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
        self.handle_shortcuts(&ctx);
        let is_hovering_file = self.handle_dropped_files(&ctx);
        let p = self.palette;

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.canvas)
                    .inner_margin(Margin::symmetric(22, 20)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                self.render_header(ui);
                ui.add_space(20.0);

                self.render_drop_zone(ui, is_hovering_file);
                ui.add_space(12.0);

                self.render_rules_card(ui);
                ui.add_space(14.0);

                self.render_action_area(ui);

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.label(
                        RichText::new("100% локально · без интернета")
                            .size(10.8)
                            .color(p.text_muted),
                    );
                });
            });
    }
}

fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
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

fn render_toggle_row(
    ui: &mut egui::Ui,
    width: f32,
    p: &Palette,
    title: &str,
    subtitle: &str,
    value: &mut bool,
) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *value = !*value;
    }

    let painter = ui.painter();
    painter.text(
        Pos2::new(rect.left(), rect.top() + 8.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(12.2, FontFamily::Name(FAMILY_MEDIUM.into())),
        p.text_primary,
    );
    painter.text(
        Pos2::new(rect.left(), rect.top() + 23.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::new(10.6, FontFamily::Proportional),
        p.text_muted,
    );

    let track_w = 34.0;
    let track_h = 20.0;
    let track = Rect::from_min_size(
        Pos2::new(rect.right() - track_w, rect.center().y - track_h * 0.5),
        Vec2::new(track_w, track_h),
    );
    let track_color = if *value { p.accent } else { p.toggle_off };
    painter.rect_filled(track, CornerRadius::same(10), track_color);
    let knob_x = if *value {
        track.right() - 10.0
    } else {
        track.left() + 10.0
    };
    painter.circle_filled(Pos2::new(knob_x, track.center().y), 7.2, p.toggle_knob);
}

fn add_primary_button(
    ui: &mut egui::Ui,
    p: &Palette,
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
        p.disabled_bg
    } else if response.is_pointer_button_down_on() {
        p.primary_pressed
    } else if response.hovered() {
        p.primary_hover
    } else {
        p.primary_bg
    };
    let fg = if enabled { p.primary_fg } else { p.disabled_fg };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.5, FontFamily::Name(FAMILY_MEDIUM.into())),
        fg,
    );
    response
}

fn add_secondary_button(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    size: Vec2,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if response.hovered() {
        p.secondary_hover
    } else {
        p.secondary_bg
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.8, FontFamily::Name(FAMILY_MEDIUM.into())),
        p.text_primary,
    );
    response
}

fn add_icon_button(
    ui: &mut egui::Ui,
    p: &Palette,
    size: Vec2,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(9), p.surface_alt);
    }
    response.on_hover_text(tooltip)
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

    let dash = 6.5f32;
    let gap = 5.0f32;
    let period = dash + gap;
    let mut dist = 0.0f32;
    let mut run: Vec<Pos2> = Vec::new();

    for i in 0..dense.len() {
        let pt = dense[i];
        let next = dense[(i + 1) % dense.len()];
        if (dist % period) < dash {
            run.push(pt);
        } else if run.len() >= 2 {
            painter.add(Shape::line(std::mem::take(&mut run), stroke));
        } else {
            run.clear();
        }
        dist += (next - pt).length();
    }
    if run.len() >= 2 {
        painter.add(Shape::line(run, stroke));
    }
}

fn draw_upload_icon(painter: &egui::Painter, center: Pos2, p: &Palette, active: bool) {
    let badge = Rect::from_center_size(center, Vec2::splat(46.0));
    painter.rect_filled(badge, CornerRadius::same(14), if active { p.accent_soft } else { p.surface_alt });
    painter.rect_stroke(
        badge,
        CornerRadius::same(14),
        Stroke::new(1.0, if active { p.accent_border } else { p.border }),
        StrokeKind::Inside,
    );
    let color = if active { p.accent } else { p.text_secondary };
    let stroke = Stroke::new(1.8, color);
    let tray_y = center.y + 8.0;
    painter.add(Shape::line(
        vec![
            Pos2::new(center.x - 8.5, tray_y - 3.0),
            Pos2::new(center.x - 8.5, tray_y + 1.0),
            Pos2::new(center.x + 8.5, tray_y + 1.0),
            Pos2::new(center.x + 8.5, tray_y - 3.0),
        ],
        stroke,
    ));
    painter.line_segment(
        [Pos2::new(center.x, center.y + 4.0), Pos2::new(center.x, center.y - 8.5)],
        stroke,
    );
    painter.add(Shape::line(
        vec![
            Pos2::new(center.x - 4.8, center.y - 3.8),
            Pos2::new(center.x, center.y - 8.8),
            Pos2::new(center.x + 4.8, center.y - 3.8),
        ],
        stroke,
    ));
}

fn draw_doc_badge(painter: &egui::Painter, rect: Rect, p: &Palette, label: &str) {
    painter.rect_filled(rect, CornerRadius::same(9), p.accent_soft);
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, p.accent_border),
        StrokeKind::Inside,
    );
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + 4.5, rect.center().y + 3.0),
        Pos2::new(rect.right() - 4.5, rect.bottom() - 6.0),
    );
    painter.rect_filled(bar, CornerRadius::same(4), p.accent);
    painter.text(
        bar.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(8.2, FontFamily::Name(FAMILY_BOLD.into())),
        Color32::WHITE,
    );
    let line_stroke = Stroke::new(1.5, p.accent.gamma_multiply(0.45));
    for i in 0..3 {
        let y = rect.top() + 9.0 + i as f32 * 4.8;
        let right = if i == 2 { rect.right() - 12.0 } else { rect.right() - 7.5 };
        painter.line_segment([Pos2::new(rect.left() + 7.5, y), Pos2::new(right, y)], line_stroke);
    }
}

fn draw_check_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.circle_filled(rect.center(), 7.5, color);
    painter.add(Shape::line(
        vec![
            Pos2::new(rect.center().x - 3.2, rect.center().y + 0.2),
            Pos2::new(rect.center().x - 0.8, rect.center().y + 2.8),
            Pos2::new(rect.center().x + 3.6, rect.center().y - 2.3),
        ],
        Stroke::new(1.9, Color32::WHITE),
    ));
}

fn draw_close_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.6, color);
    painter.line_segment([center + Vec2::new(-4.5, -4.5), center + Vec2::new(4.5, 4.5)], s);
    painter.line_segment([center + Vec2::new(-4.5, 4.5), center + Vec2::new(4.5, -4.5)], s);
}

fn draw_replace_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(1.5, color);
    painter.line_segment([center + Vec2::new(-5.0, -2.5), center + Vec2::new(5.0, -2.5)], s);
    painter.add(Shape::line(
        vec![
            center + Vec2::new(2.2, -5.0),
            center + Vec2::new(5.2, -2.5),
            center + Vec2::new(2.2, 0.0),
        ],
        s,
    ));
    painter.line_segment([center + Vec2::new(-5.0, 2.5), center + Vec2::new(5.0, 2.5)], s);
    painter.add(Shape::line(
        vec![
            center + Vec2::new(-2.2, 0.0),
            center + Vec2::new(-5.2, 2.5),
            center + Vec2::new(-2.2, 5.0),
        ],
        s,
    ));
}

fn draw_chevron(painter: &egui::Painter, center: Pos2, color: Color32, up: bool) {
    let s = Stroke::new(1.5, color);
    let dy = if up { 2.0 } else { -2.0 };
    painter.add(Shape::line(
        vec![
            Pos2::new(center.x - 4.0, center.y + dy),
            Pos2::new(center.x, center.y - dy),
            Pos2::new(center.x + 4.0, center.y + dy),
        ],
        s,
    ));
}

fn draw_sun_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.circle_stroke(center, 3.8, Stroke::new(1.5, color));
    let s = Stroke::new(1.4, color);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = Vec2::new(a.cos(), a.sin());
        painter.line_segment([center + dir * 6.0, center + dir * 7.8], s);
    }
}

fn draw_moon_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let mut pts = Vec::with_capacity(28);
    let r = 6.2f32;
    let start_outer = 0.25f32;
    let end_outer = std::f32::consts::TAU - 1.55;
    for i in 0..=16 {
        let a = start_outer + (end_outer - start_outer) * (i as f32 / 16.0);
        pts.push(center + Vec2::new(a.cos() * r, a.sin() * r));
    }
    let p_start = pts[0];
    let p_end = *pts.last().unwrap();
    let ic = center + Vec2::new(3.0, -2.5);
    let ir = 5.0f32;
    let a1 = (p_end.y - ic.y).atan2(p_end.x - ic.x);
    let a2 = (p_start.y - ic.y).atan2(p_start.x - ic.x);
    let mut diff = a2 - a1;
    while diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    }
    while diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    for i in 1..12 {
        let a = a1 + diff * (i as f32 / 12.0);
        pts.push(ic + Vec2::new(a.cos() * ir, a.sin() * ir));
    }
    painter.add(Shape::closed_line(pts, Stroke::new(1.5, color)));
}
