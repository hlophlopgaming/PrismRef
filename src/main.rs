// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod drawing;
mod locale;
mod paint;
mod panel;
mod simplify;
mod study;
mod theme;
#[cfg(target_arch = "wasm32")]
mod web;
mod work;

use desktop::{Done, Import, Job, Source, Worker, image_path};
use eframe::egui::{
    self, Align, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2,
};
use locale::choose;
use panel::StudyPanel;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::{Arc, mpsc::TryRecvError};
use study::{Mode, Settings, StudyFrame};
use theme::Theme;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1160.0, 760.0])
            .with_min_inner_size([570.0, 480.0])
            .with_drag_and_drop(true),
        #[cfg(target_os = "linux")]
        event_loop_builder: linux_drop_backend(),
        ..Default::default()
    };
    eframe::run_native(
        "PrismRef",
        options,
        Box::new(move |cc| PrismRef::create(cc, path.map(Import::Path))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(target_os = "linux")]
fn linux_drop_backend() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    // Winit 0.30 emits file-drop events on X11, but not on native Wayland.
    let available = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    (available("WAYLAND_DISPLAY") && available("DISPLAY")).then(|| {
        let use_x11: eframe::EventLoopBuilderHook = Box::new(|builder| {
            builder.with_x11();
        });
        use_x11
    })
}

struct PrismRef {
    worker: Worker,
    panel: StudyPanel,
    source: Option<Source>,
    frame: Option<(Settings, Arc<StudyFrame>)>,
    submitted: Option<Settings>,
    pending_import: Option<Import>,
    busy: Option<&'static str>,
    dark: bool,
    status: Option<String>,
    error: Option<String>,
}

impl PrismRef {
    fn create(
        cc: &eframe::CreationContext<'_>,
        import: Option<Import>,
    ) -> Result<Box<dyn eframe::App>, Box<dyn std::error::Error + Send + Sync>> {
        let mut app = Self::new(&cc.egui_ctx, import)?;
        if let Some(storage) = cc.storage {
            if let Some(preferences) = eframe::get_value(storage, "study-preferences") {
                app.panel.settings.apply_preferences(preferences);
            }
            app.dark = eframe::get_value(storage, "dark").unwrap_or(true);
            locale::use_russian(eframe::get_value(storage, "russian").unwrap_or(false));
            app.theme().apply(&cc.egui_ctx, app.dark);
        }
        Ok(Box::new(app))
    }

    fn new(ctx: &egui::Context, import: Option<Import>) -> std::io::Result<Self> {
        Theme::setup(ctx);
        Theme::DARK.apply(ctx, true);
        Ok(Self {
            worker: Worker::spawn(ctx.clone())?,
            panel: StudyPanel::default(),
            source: None,
            frame: None,
            submitted: None,
            pending_import: import,
            busy: None,
            dark: true,
            status: None,
            error: None,
        })
    }

    fn theme(&self) -> Theme {
        if self.dark { Theme::DARK } else { Theme::LIGHT }
    }

    fn start(&mut self, job: Job) {
        let status = match &job {
            Job::Open(Import::Dialog) => choose("Choose an image…", "Выберите изображение…"),
            Job::Open(_) => choose("Opening image…", "Открытие изображения…"),
            Job::Clear => choose("Clearing image…", "Очистка изображения…"),
            Job::Render(settings) if settings.mode == Mode::Drawing => {
                choose("Generating drawing…", "Построение рисунка…")
            }
            Job::Render(_) => choose("Updating study…", "Обновление исследования…"),
            Job::ChooseModel(_) => choose("Opening ONNX model…", "Открытие модели ONNX…"),
            Job::Export { .. } => choose("Exporting PNG…", "Экспорт PNG…"),
        };
        if self.worker.jobs.try_send(job).is_ok() {
            self.busy = Some(status);
            self.error = None;
            self.status = None;
        } else {
            self.error = Some(
                choose(
                    "The image worker is unavailable. Try reopening PrismRef.",
                    "Обработка недоступна. Попробуйте открыть PrismRef заново.",
                )
                .into(),
            );
        }
    }

    fn schedule(&mut self) {
        if self.busy.is_some() {
            return;
        }
        if let Some(import) = self.pending_import.take() {
            self.start(Job::Open(import));
        } else if self.source.is_some() && self.submitted != Some(self.panel.settings) {
            self.submitted = Some(self.panel.settings);
            self.start(Job::Render(self.panel.settings));
        }
    }

    fn current_frame(&self) -> Option<&Arc<StudyFrame>> {
        self.frame
            .as_ref()
            .filter(|(settings, _)| *settings == self.panel.settings)
            .map(|(_, frame)| frame)
    }

    fn export(&mut self) {
        if let Some(frame) = self
            .current_frame()
            .filter(|_| self.busy.is_none() && self.pending_import.is_none())
            .cloned()
        {
            self.start(Job::Export {
                frame,
                settings: self.panel.settings,
            });
        }
    }

    fn header(&mut self, ui: &mut Ui, theme: Theme) {
        let compact = ui.available_width() < 470.0;
        ui.horizontal(|ui| {
            prism_mark(ui, theme, 27.0);
            ui.label(theme.heading("PrismRef", 22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(choose("Settings", "Настройки"), |ui| {
                    ui.label(choose("Theme", "Тема"));
                    let was_dark = self.dark;
                    ui.selectable_value(&mut self.dark, true, choose("Dark", "Тёмная"));
                    ui.selectable_value(&mut self.dark, false, choose("Light", "Светлая"));
                    if self.dark != was_dark {
                        self.theme().apply(ui.ctx(), self.dark);
                        ui.close();
                    }
                    ui.separator();
                    ui.label(choose("Language", "Язык"));
                    let mut russian = locale::russian();
                    ui.selectable_value(&mut russian, false, "English");
                    ui.selectable_value(&mut russian, true, "Русский");
                    if russian != locale::russian() {
                        locale::use_russian(russian);
                        ui.close();
                    }
                });
                if !compact && self.source.is_some() {
                    self.file_actions(ui, theme);
                }
            });
        });
        if compact && self.source.is_some() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.file_actions(ui, theme);
            });
        }
    }

    fn file_actions(&mut self, ui: &mut Ui, theme: Theme) {
        let export =
            self.current_frame().is_some() && self.busy.is_none() && self.pending_import.is_none();
        let label = choose("Export PNG", "Экспорт PNG");
        let button = if export {
            primary(label, theme)
        } else {
            egui::Button::new(label)
        };
        let response = ui.add_enabled(export, button);
        if let Some(source) = &self.source {
            response.clone().on_hover_text(format!(
                "{}: {} × {}",
                choose("PNG output", "Размер PNG"),
                source.pixels.width(),
                source.pixels.height()
            ));
        }
        if response.clicked() {
            self.export();
        }
        if ui.button(choose("Open image…", "Открыть…")).clicked() {
            self.pending_import = Some(Import::Dialog);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, theme: Theme) {
        ui.horizontal_wrapped(|ui| self.panel.mode_controls(ui, theme));
    }

    fn reset_source_view(&mut self) {
        self.frame = None;
        self.submitted = None;
        self.panel.reset_source();
    }

    fn empty_workspace(&mut self, ui: &mut Ui, theme: Theme) {
        let rect = ui.available_rect_before_wrap();
        let card = Rect::from_center_size(rect.center(), vec2(rect.width().min(480.0), 230.0));
        ui.painter().rect_filled(card, 18.0, theme.surface);
        ui.painter().rect_stroke(
            card,
            18.0,
            Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(card.shrink(16.0))
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                prism_mark(ui, theme, 34.0);
                ui.label(theme.heading(choose("Open a reference", "Открыть референс"), 27.0));
                ui.label(
                    RichText::new(choose(
                        "Drop an image here or paste from the clipboard.",
                        "Перетащите изображение сюда или вставьте из буфера.",
                    ))
                    .color(theme.muted),
                );
                ui.add_space(12.0);
                ui.allocate_ui(vec2(ui.available_width(), 34.0), |ui| {
                    ui.columns(2, |columns| {
                        columns[0].with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(primary(choose("Open image…", "Открыть файл…"), theme))
                                .clicked()
                            {
                                self.pending_import = Some(Import::Dialog);
                            }
                        });
                        columns[1].with_layout(Layout::left_to_right(Align::Center), |ui| {
                            if ui.button(choose("Paste image", "Вставить")).clicked() {
                                self.pending_import = Some(Import::Clipboard);
                            }
                        });
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("PNG, JPEG, WebP, GIF, BMP")
                        .small()
                        .color(theme.muted),
                );
            },
        );
    }

    fn footer(&mut self, ui: &mut Ui, theme: Theme) {
        ui.horizontal(|ui| {
            ui.set_min_height(31.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.source.is_some() {
                    ui.allocate_ui_with_layout(
                        vec2(140.0, 31.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            self.panel.zoom_controls(ui);
                        },
                    );
                    ui.separator();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if self.source.is_some()
                        && ui
                            .add_enabled(
                                self.busy.is_none() && self.pending_import.is_none(),
                                egui::Button::new(choose("Clear image", "Очистить")),
                            )
                            .clicked()
                    {
                        self.start(Job::Clear);
                    }
                    let (message, color) = if let Some(status) = self.busy {
                        ui.add(egui::Spinner::new().size(15.0).color(theme.accent_text));
                        (status.to_owned(), theme.muted)
                    } else if let Some(error) = &self.error {
                        (error.clone(), theme.danger)
                    } else if let Some(status) = &self.status {
                        (status.clone(), theme.accent_text)
                    } else if let Some(source) = &self.source {
                        let (w, h) = source.dimensions;
                        (format!("{} ({w} × {h})", source.name), theme.muted)
                    } else {
                        return;
                    };
                    ui.add(
                        egui::Label::new(RichText::new(&message).color(color).size(12.0))
                            .truncate(),
                    )
                    .on_hover_text(message);
                });
            });
        });
    }

    fn process(&mut self, ctx: &egui::Context) {
        match self.worker.results.try_recv() {
            Ok(result) => {
                self.busy = None;
                match result {
                    Ok(Done::Opened(source)) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                            "PrismRef — {}",
                            source.name
                        )));
                        self.source = Some(source);
                        self.reset_source_view();
                    }
                    Ok(Done::Cleared) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Title("PrismRef".into()));
                        self.source = None;
                        self.reset_source_view();
                    }
                    Ok(Done::Rendered { frame, settings }) => {
                        if settings == self.panel.settings && self.pending_import.is_none() {
                            self.panel.upload(ctx, &frame.image);
                            self.frame = Some((settings, frame));
                        } else {
                            self.submitted = None;
                        }
                    }
                    Ok(Done::Exported(path)) => {
                        self.status = Some(format!(
                            "{} {}",
                            choose("Saved", "Сохранено"),
                            path.display()
                        ))
                    }
                    Ok(Done::ModelLoaded) => {
                        self.frame = None;
                        self.submitted = None;
                    }
                    Ok(Done::Cancelled) => (),
                    Err(error) => self.error = Some(error),
                }
            }
            Err(TryRecvError::Empty) => (),
            Err(TryRecvError::Disconnected) if self.busy.is_some() => {
                self.busy = None;
                self.error = Some(
                    choose(
                        "The image worker stopped. Try reopening PrismRef.",
                        "Обработка остановилась. Попробуйте открыть PrismRef заново.",
                    )
                    .into(),
                );
            }
            Err(TryRecvError::Disconnected) => (),
        }
        let dropped = ctx.input_mut(|input| std::mem::take(&mut input.raw.dropped_files));
        #[cfg(not(target_arch = "wasm32"))]
        let dropped_image = dropped
            .iter()
            .find(|file| image_path(file.path()))
            .map(|file| Import::Path(file.path().to_owned()));
        #[cfg(target_arch = "wasm32")]
        let dropped_image = dropped
            .iter()
            .find(|file| image_path(file.path()))
            .cloned()
            .map(Import::Dropped);
        if let Some(import) = dropped_image {
            self.pending_import = Some(import);
        } else if !dropped.is_empty() {
            self.status = None;
            self.error = Some(
                choose(
                    "Drop a PNG, JPEG, WebP, GIF or BMP image.",
                    "Перетащите изображение PNG, JPEG, WebP, GIF или BMP.",
                )
                .into(),
            );
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.pending_import = Some(Import::Dialog);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|event| {
                if let egui::Event::PasteImage(image) = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            self.pending_import = Some(Import::Pasted(image));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::E)) {
            self.export();
        }
        self.schedule();
    }

    fn layout(&mut self, ui: &mut Ui) {
        let theme = self.theme();
        let window = ui.max_rect();
        let bar = egui::Frame::new()
            .fill(theme.surface)
            .stroke(Stroke::new(1.0, theme.border))
            .inner_margin(egui::Margin::symmetric(14, 8));
        egui::Panel::top("header")
            .frame(bar)
            .show(ui, |ui| self.header(ui, theme));
        if self.source.is_some() || self.busy.is_some() || self.error.is_some() {
            egui::Panel::bottom("footer")
                .frame(bar)
                .show(ui, |ui| self.footer(ui, theme));
        }
        if self.source.is_some() {
            egui::Panel::top("modes")
                .frame(
                    bar.fill(theme.canvas)
                        .inner_margin(egui::Margin::symmetric(14, 7)),
                )
                .show(ui, |ui| self.toolbar(ui, theme));
        }
        if let Some(source) = &self.source {
            let frame = self.current_frame().cloned();
            if self.panel.show(
                ui,
                theme,
                &source.pixels,
                frame.as_deref(),
                self.busy.is_some(),
            ) {
                self.start(Job::ChooseModel(self.panel.settings.drawing_style));
            }
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(theme.stage).inner_margin(16))
                .show(ui, |ui| self.empty_workspace(ui, theme));
        }
        drop_overlay(ui.ctx(), window, theme, self.source.is_some());
        self.schedule();
    }
}

impl eframe::App for PrismRef {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(
            storage,
            "study-preferences",
            &self.panel.settings.preferences(),
        );
        eframe::set_value(storage, "dark", &self.dark);
        eframe::set_value(storage, "russian", &locale::russian());
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.process(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.layout(ui);
    }
}

fn drop_overlay(ctx: &egui::Context, window: Rect, theme: Theme, replacing: bool) {
    let Some(accepted) = ctx.input(|input| {
        let files = &input.raw.hovered_files;
        (!files.is_empty()).then(|| {
            files
                .iter()
                .any(|file| file.path.as_deref().is_none_or(image_path))
        })
    }) else {
        return;
    };
    let (label, accent) = if !accepted {
        (
            choose(
                "Unsupported image format",
                "Формат изображения не поддерживается",
            ),
            theme.danger,
        )
    } else if replacing {
        (
            choose(
                "Drop to replace the image",
                "Отпустите, чтобы заменить изображение",
            ),
            theme.accent_text,
        )
    } else {
        (
            choose(
                "Drop to open the image",
                "Отпустите, чтобы открыть изображение",
            ),
            theme.accent_text,
        )
    };
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("file-drop"),
    ));
    let area = window.shrink(8.0);
    painter.rect_filled(area, 12.0, theme.stage.gamma_multiply(0.65));
    painter.rect_stroke(area, 12.0, Stroke::new(2.0, accent), StrokeKind::Inside);
    let card = Rect::from_center_size(area.center(), vec2(area.width().min(410.0) - 24.0, 66.0));
    painter.rect_filled(card, 10.0, theme.surface);
    painter.rect_stroke(card, 10.0, Stroke::new(1.0, accent), StrokeKind::Inside);
    painter.text(
        card.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(17.0),
        theme.text,
    );
}

fn primary(text: &str, theme: Theme) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).color(theme.on_accent))
        .fill(theme.accent)
        .min_size(vec2(0.0, 34.0))
}

fn prism_mark(ui: &mut Ui, theme: Theme, side: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let place = |x: f32, y: f32| rect.min + vec2(x * side, y * side);
    let top = place(0.46, 0.16);
    let left = place(0.10, 0.81);
    let right = place(0.81, 0.81);
    let edge = Stroke::new(if side > 40.0 { 2.5 } else { 1.7 }, theme.accent_text);
    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(
        vec![top, right, left],
        theme.raised,
        edge,
    ));
    for (i, color) in [theme.accent, theme.prism_warm, theme.prism_cool]
        .into_iter()
        .enumerate()
    {
        painter.line_segment(
            [
                place(0.60 + 0.028 * i as f32, 0.43 + 0.054 * i as f32),
                place(0.98, 0.27 + 0.22 * i as f32),
            ],
            Stroke::new(edge.width, color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn file_drop_opens_and_replaces_a_reference() {
        #[derive(Debug)]
        struct File(PathBuf);
        impl egui::DroppedFile for File {
            fn path(&self) -> &std::path::Path {
                &self.0
            }
            fn bytes(&self) -> Result<Vec<u8>, String> {
                std::fs::read(&self.0).map_err(|err| err.to_string())
            }
        }
        fn draw(
            ctx: &egui::Context,
            app: &mut PrismRef,
            input: egui::RawInput,
        ) -> egui::FullOutput {
            let mut output = ctx.run_ui(input, |ui| {
                app.process(ui.ctx());
                app.layout(ui);
            });
            output.textures_delta.clear();
            output
        }
        let temporary = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = PrismRef::new(&ctx, None).unwrap();
        let rejected = temporary.path().join("letter.txt");
        for (index, color) in [[108, 31, 170, 255], [22, 173, 94, 255]]
            .into_iter()
            .enumerate()
        {
            let path = temporary.path().join(format!("Reference {index}.PNG"));
            image::RgbaImage::from_pixel(30, 20, image::Rgba(color))
                .save(&path)
                .unwrap();
            let hover = draw(
                &ctx,
                &mut app,
                egui::RawInput {
                    hovered_files: vec![egui::HoveredFile {
                        path: Some(path.clone()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            let message = if index == 0 {
                "Drop to open the image"
            } else {
                "Drop to replace the image"
            };
            assert!(hover.shapes.iter().any(|entry| matches!(&entry.shape, egui::Shape::Text(shape) if shape.galley.text() == message)));
            draw(
                &ctx,
                &mut app,
                egui::RawInput {
                    dropped_files: vec![Arc::new(File(rejected.clone())), Arc::new(File(path))],
                    ..Default::default()
                },
            );
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.busy.is_some() || app.current_frame().is_none() {
                assert!(Instant::now() < deadline, "drop stalled: {:?}", app.error);
                draw(&ctx, &mut app, egui::RawInput::default());
                thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(app.current_frame().unwrap().image.get_pixel(0, 0).0, color);
        }
        draw(
            &ctx,
            &mut app,
            egui::RawInput {
                dropped_files: vec![Arc::new(File(rejected))],
                ..Default::default()
            },
        );
        assert!(app.error.is_some());
        assert_eq!(app.source.unwrap().name, "Reference 1.PNG");
    }

    #[test]
    fn opens_a_reference_and_switches_study_mode_from_the_toolbar() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("reference.png");
        image::RgbaImage::from_pixel(96, 64, image::Rgba([180, 80, 40, 255]))
            .save(&path)
            .unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = PrismRef::new(&ctx, Some(Import::Path(path))).unwrap();
        fn draw(
            ctx: &egui::Context,
            app: &mut PrismRef,
            events: Vec<egui::Event>,
            width: f32,
        ) -> egui::FullOutput {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 760.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.process(ui.ctx());
                    app.layout(ui);
                },
            );
            output.textures_delta.clear();
            output
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        let click = loop {
            let frame = draw(&ctx, &mut app, Vec::new(), 1160.0);
            assert!(Instant::now() < deadline, "open stalled: {:?}", app.error);
            if app.current_frame().is_some() {
                let nodes = &frame
                    .platform_output
                    .accesskit_update
                    .as_ref()
                    .unwrap()
                    .nodes;
                if let Some(bounds) = nodes
                    .iter()
                    .filter(|(_, node)| node.label() == Some("Values"))
                    .find_map(|(_, node)| node.bounds())
                {
                    break egui::pos2(
                        ((bounds.x0 + bounds.x1) / 2.0) as f32,
                        ((bounds.y0 + bounds.y1) / 2.0) as f32,
                    );
                }
            }
            thread::sleep(Duration::from_millis(5));
        };
        let click_button = |app: &mut PrismRef, pos, width| {
            for pressed in [true, false] {
                let output = draw(
                    &ctx,
                    app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    width,
                );
                assert!(!output.shapes.is_empty());
            }
        };
        click_button(&mut app, click, 1160.0);
        assert_eq!(app.panel.settings.mode, Mode::Values);
        while app.current_frame().is_none() {
            assert!(Instant::now() < deadline, "render stalled: {:?}", app.error);
            draw(&ctx, &mut app, Vec::new(), 1160.0);
            thread::sleep(Duration::from_millis(5));
        }
        let frame = app.current_frame().unwrap();
        assert_eq!(frame.values.len(), 5);
        assert_eq!(frame.image.dimensions(), (96, 64));
        let narrow = draw(&ctx, &mut app, Vec::new(), 570.0);
        let text_shape = |label| {
            narrow
                .shapes
                .iter()
                .find_map(|entry| match &entry.shape {
                    egui::Shape::Text(shape) if shape.galley.text() == label => Some(shape),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label} missing at minimum window width"))
        };
        let brand = text_shape("PrismRef");
        let open = text_shape("Open image…");
        assert!(brand.pos.x + brand.galley.rect.width() < open.pos.x);
        let clear = text_shape("Clear image");
        let zoom = text_shape("100%");
        assert_eq!(zoom.galley.rows.len(), 1);
        assert!((clear.pos.y - zoom.pos.y).abs() < 5.0);
        assert!(clear.pos.x + clear.galley.rect.width() < zoom.pos.x);
        click_button(
            &mut app,
            clear.pos + clear.galley.rect.center().to_vec2(),
            570.0,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.source.is_some() {
            assert!(Instant::now() < deadline, "clear stalled: {:?}", app.error);
            draw(&ctx, &mut app, Vec::new(), 600.0);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(app.current_frame().is_none());
        let empty = draw(&ctx, &mut app, Vec::new(), 600.0);
        assert!(empty.shapes.iter().any(|entry| {
            matches!(&entry.shape, egui::Shape::Text(shape) if shape.galley.text() == "Paste image")
        }));

        let image = egui::ColorImage::filled([8, 6], egui::Color32::GREEN);
        draw(
            &ctx,
            &mut app,
            vec![egui::Event::PasteImage(Arc::new(image))],
            600.0,
        );
        while app.current_frame().is_none() {
            assert!(Instant::now() < deadline, "paste stalled: {:?}", app.error);
            draw(&ctx, &mut app, Vec::new(), 600.0);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.source.as_ref().unwrap().dimensions, (8, 6));
    }
}

#[cfg(test)]
mod diag_sidebar {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn sidebar_diag() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("reference.png");
        image::RgbaImage::from_pixel(96, 64, image::Rgba([180, 80, 40, 255]))
            .save(&path)
            .unwrap();
        for width in [495.0, 570.0, 789.0, 790.0, 800.0, 1160.0] {
            let ctx = egui::Context::default();
            ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
            let mut app = PrismRef::new(&ctx, Some(Import::Path(path.clone()))).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let viewport = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 701.0));
            let (key_colors, covered) = loop {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        ..Default::default()
                    },
                    |ui| {
                        app.process(ui.ctx());
                        app.layout(ui);
                    },
                );
                let key_colors = output.shapes.iter().enumerate().find_map(|(index, entry)| {
                    match &entry.shape {
                        egui::Shape::Text(shape) if shape.galley.text() == "Key colors" => {
                            Some((index, shape.pos, entry.clip_rect))
                        }
                        _ => None,
                    }
                });
                let covered = key_colors.is_some_and(|(index, position, _)| {
                    output.shapes[index + 1..].iter().any(|entry| {
                        matches!(&entry.shape, egui::Shape::Rect(rect) if rect.fill.a() == 255 && rect.rect.contains(position))
                    })
                });
                let key_colors = key_colors.map(|(_, position, clip)| (position, clip));
                output.textures_delta.clear();
                if app.current_frame().is_some() {
                    break (key_colors, covered);
                }
                assert!(Instant::now() < deadline, "stalled");
                thread::sleep(Duration::from_millis(5));
            };
            println!("width {width}: {key_colors:?}, covered={covered}");
            assert!(
                key_colors.is_some_and(|(position, clip)| {
                    viewport.contains(position) && clip.contains(position)
                }) && !covered,
                "color controls are invisible at width {width}: {key_colors:?}, covered={covered}"
            );
        }
    }
}
