// SPDX-License-Identifier: GPL-3.0-or-later
use crate::locale::{Text, choose, text};
use crate::theme::Theme;
use crate::{
    drawing, paint, simplify,
    study::{GridShape, Lab, Mode, Settings, StudyFrame, hsl, linear},
};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};
use image::RgbaImage;

const MAX_ZOOM: f32 = 8.0;
const SIDEBAR: f32 = 288.0;

#[derive(Default)]
pub struct StudyPanel {
    pub settings: Settings,
    zoom: Camera,
    texture: Option<egui::TextureHandle>,
    mix_hex: String,
}

struct Camera {
    scale: f32,
    offset: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset: Vec2::ZERO,
        }
    }
}

impl Camera {
    fn zoom(&mut self, amount: f32, anchor: Vec2) {
        let next = (self.scale * amount).clamp(1.0, MAX_ZOOM);
        self.offset = anchor + (self.offset - anchor) * (next / self.scale);
        self.scale = next;
    }

    fn image_rect(&mut self, stage: Rect, size: Vec2) -> Rect {
        let limits = ((size - stage.size()) / 2.0).max(Vec2::ZERO);
        self.offset = self.offset.clamp(-limits, limits);
        Rect::from_center_size(stage.center() + self.offset, size)
    }
}

impl StudyPanel {
    pub fn reset_source(&mut self) {
        self.settings.picked = None;
        self.settings.extract_colors = false;
        self.mix_hex.clear();
        self.settings.highlighted = 0;
        self.zoom = Camera::default();
        self.texture = None;
    }

    pub fn upload(&mut self, ctx: &egui::Context, image: &RgbaImage) {
        let data = egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        let options = egui::TextureOptions::LINEAR;
        if let Some(texture) = &mut self.texture {
            texture.set(data, options);
        } else {
            self.texture = Some(ctx.load_texture("Ref study", data, options));
        }
    }

    /// Draws the same mode tabs and zoom controls in either host.
    pub fn mode_controls(&mut self, ui: &mut Ui, theme: Theme) {
        for mode in Mode::ALL {
            let selected = mode == self.settings.mode;
            let label = RichText::new(mode.label()).color(if selected {
                theme.on_accent
            } else {
                theme.text
            });
            let button = egui::Button::new(label)
                .fill(if selected { theme.accent } else { theme.raised })
                .selected(selected);
            if ui.add(button).clicked() {
                self.settings.mode = mode;
            }
        }
        self.zoom_controls(ui);
    }

    pub fn zoom_controls(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(self.texture.is_some(), |ui| {
            if ui
                .add_enabled(self.zoom.scale > 1.0, egui::Button::new("−"))
                .on_hover_text(text(Text::ZoomOut))
                .clicked()
            {
                self.zoom.zoom(1.0 / 1.6, Vec2::ZERO);
            }
            if ui
                .button(format!("{:.0}%", self.zoom.scale * 100.0))
                .on_hover_text(text(Text::Fit))
                .clicked()
            {
                self.zoom = Camera::default();
            }
            if ui
                .add_enabled(self.zoom.scale < MAX_ZOOM, egui::Button::new("+"))
                .on_hover_text(text(Text::ZoomIn))
                .clicked()
            {
                self.zoom.zoom(1.6, Vec2::ZERO);
            }
        });
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        theme: Theme,
        source: &RgbaImage,
        frame: Option<&StudyFrame>,
        busy: bool,
    ) -> bool {
        let wide = ui.available_width() >= 790.0;
        let mut choose_model = false;
        if wide {
            let available = ui.available_rect_before_wrap();
            let sidebar = Rect::from_min_max(
                pos2(available.max.x - SIDEBAR, available.min.y),
                available.max,
            );
            let center = Rect::from_min_max(available.min, pos2(sidebar.min.x, available.max.y));
            ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar), |ui| {
                egui::Frame::new()
                    .fill(theme.surface)
                    .stroke(Stroke::new(1.0, theme.border))
                    .inner_margin(16)
                    .show(ui, |ui| {
                        choose_model = self.controls(ui, theme, frame, busy);
                    });
            });
            ui.scope_builder(egui::UiBuilder::new().max_rect(center), |ui| {
                egui::Frame::new().fill(theme.canvas).show(ui, |ui| {
                    self.stage(ui, theme, source, center.size())
                });
            });
            return choose_model;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.canvas).inner_margin(14))
            .show(ui, |ui| {
                let height = ui.available_height();
                let stage_height = if wide {
                    height
                } else {
                    (height * 0.58).max(160.0)
                };
                self.stage(ui, theme, source, vec2(ui.available_width(), stage_height));
                if !wide {
                    ui.add_space(6.0);
                    choose_model = self.controls(ui, theme, frame, busy);
                }
            });
        choose_model
    }

    fn stage(&mut self, ui: &mut Ui, theme: Theme, source: &RgbaImage, size: Vec2) {
        let (stage, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(stage);
        painter.rect_filled(stage, 12.0, theme.stage);
        painter.rect_stroke(
            stage,
            12.0,
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );
        let Some(texture) = &self.texture else {
            painter.text(
                stage.center(),
                Align2::CENTER_CENTER,
                text(Text::Preparing),
                FontId::proportional(14.0),
                theme.muted,
            );
            return;
        };
        let bounds = stage.shrink(18.0);
        let pixels = vec2(source.width() as f32, source.height() as f32);
        let fit = (bounds.width() / pixels.x)
            .min(bounds.height() / pixels.y)
            .max(0.01);
        if response.hovered() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if let Some(pointer) = response.hover_pos() {
                self.zoom
                    .zoom((wheel * 0.0025).exp() * pinch, pointer - bounds.center());
            }
        }
        if response.dragged() {
            self.zoom.offset += response.drag_delta();
        }
        let image_rect = self.zoom.image_rect(bounds, pixels * fit * self.zoom.scale);
        let painter = ui.painter_at(bounds);
        let shade = theme.raised;
        painter.rect_filled(image_rect, 0.0, shade);
        painter.image(
            texture.id(),
            image_rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        painter.rect_stroke(
            image_rect,
            0.0,
            Stroke::new(1.0, theme.border),
            StrokeKind::Outside,
        );
        if let Some(pointer) = response
            .hover_pos()
            .filter(|p| bounds.contains(*p) && image_rect.contains(*p))
        {
            ui.ctx()
                .set_cursor_icon(if response.dragged() && self.zoom.scale > 1.0 {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Crosshair
                });
            if response.clicked() {
                let uv = (pointer - image_rect.min) / image_rect.size();
                let x = ((uv.x * pixels.x) as u32).min(source.width() - 1);
                let y = ((uv.y * pixels.y) as u32).min(source.height() - 1);
                let [r, g, b, a] = source.get_pixel(x, y).0;
                if a != 0 {
                    self.settings.picked = Some([r, g, b]);
                    self.settings.mode = Mode::Original;
                }
            }
        }
    }

    fn controls(
        &mut self,
        ui: &mut Ui,
        theme: Theme,
        frame: Option<&StudyFrame>,
        busy: bool,
    ) -> bool {
        let mut choose_model = false;
        let width = ui.available_width();
        ui.set_width(width);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(width);
                ui.heading(self.settings.mode.label());
                match self.settings.mode {
                    Mode::Original => {
                        self.picker(ui, theme, frame);
                        ui.separator();
                        self.palette(ui, theme, frame);
                        ui.separator();
                        self.paint_mix(ui, theme, frame);
                    }
                    Mode::Simplify => {
                        ui.horizontal_wrapped(|ui| {
                            for method in simplify::Method::ALL {
                                ui.selectable_value(
                                    &mut self.settings.simplify_method,
                                    method,
                                    method.label(),
                                );
                            }
                        });
                        ui.label(
                            RichText::new(self.settings.simplify_method.description())
                                .color(theme.muted),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.settings.detail, 1..=15)
                                .text(text(Text::Details)),
                        );
                    }
                    Mode::Values => self.values(ui, theme, frame),
                    Mode::Notan => {
                        ui.label(RichText::new(text(Text::NotanHint)).color(theme.muted));
                        ui.add(
                            egui::Slider::new(&mut self.settings.notan_balance, -20..=20)
                                .text(text(Text::Balance))
                                .custom_formatter(|value, _| format!("{:.2}", value / 20.0))
                                .custom_parser(|value| value.parse::<f64>().ok().map(|n| n * 20.0)),
                        );
                        ui.checkbox(&mut self.settings.invert_notan, text(Text::Invert));
                    }
                    Mode::Drawing => {
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut self.settings.drawing_style,
                                drawing::Style::Sketch,
                                text(Text::Sketch),
                            );
                            ui.selectable_value(
                                &mut self.settings.drawing_style,
                                drawing::Style::Contours,
                                text(Text::Contours),
                            );
                        });
                        ui.label(
                            RichText::new("Informative Drawings · Chan, Durand & Isola")
                                .color(theme.muted),
                        );
                        choose_model = ui
                            .add_enabled(!busy, egui::Button::new(text(Text::Model)))
                            .clicked();
                    }
                    Mode::Temperature => {
                        ui.label(RichText::new(text(Text::WarmCool)).color(theme.muted));
                        ui.add(
                            egui::Slider::new(&mut self.settings.temperature_balance, -20..=20)
                                .text(text(Text::Balance))
                                .custom_formatter(|value, _| format!("{:.2}", value / 20.0))
                                .custom_parser(|value| value.parse::<f64>().ok().map(|n| n * 20.0)),
                        );
                    }
                }
                if matches!(
                    self.settings.mode,
                    Mode::Values | Mode::Notan | Mode::Temperature | Mode::Simplify
                ) {
                    ui.add_space(4.0);
                    ui.label(text(Text::Smoothing));
                    ui.horizontal_wrapped(|ui| {
                        for (radius, label) in [
                            (0, text(Text::None)),
                            (5, text(Text::Subtle)),
                            (14, text(Text::Strong)),
                        ] {
                            ui.selectable_value(&mut self.settings.smoothing, radius, label);
                        }
                    });
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                self.grid(ui);
            });
        choose_model
    }

    fn picker(&mut self, ui: &mut Ui, theme: Theme, frame: Option<&StudyFrame>) {
        ui.label(RichText::new(text(Text::PickerHint)).color(theme.muted));
        let Some([r, g, b]) = self.settings.picked else {
            return;
        };
        let rgb = [r, g, b];
        let hex = format!("#{r:02X}{g:02X}{b:02X}");
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, 7.0, Color32::from_rgb(r, g, b));
        ui.painter().rect_stroke(
            rect,
            7.0,
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );
        ui.horizontal_wrapped(|ui| {
            ui.monospace(&hex);
            if ui.button(text(Text::CopyHex)).clicked() {
                ui.ctx().copy_text(hex);
            }
        });
        let lab = Lab::from_rgb(rgb);
        let [h, s, l] = hsl(rgb);
        egui::Grid::new("color-values")
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for (name, value) in [
                    ("RGB", format!("{r}, {g}, {b}")),
                    (
                        "HSL",
                        format!("{h:.0}°, {:.0}%, {:.0}%", s * 100.0, l * 100.0),
                    ),
                    ("Lab", format!("{:.1}, {:.1}, {:.1}", lab.l, lab.a, lab.b)),
                    (
                        choose("Hue group", "Группа оттенков"),
                        hue_name(rgb, h).to_owned(),
                    ),
                    (
                        text(Text::Temperature),
                        match lab.warmth() {
                            v if v > 25.0 => text(Text::VeryWarm),
                            v if v >= 5.0 => text(Text::Warm),
                            v if v < -25.0 => text(Text::VeryCool),
                            v if v <= -5.0 => text(Text::Cool),
                            _ => text(Text::Neutral),
                        }
                        .to_owned(),
                    ),
                ] {
                    ui.label(RichText::new(name).color(theme.muted));
                    ui.label(value);
                    ui.end_row();
                }
            });
        ui.add(
            egui::Slider::new(&mut self.settings.similarity, 0..=50).text(text(Text::Similarity)),
        );
        if let Some(matching) = frame.and_then(|frame| frame.matching) {
            ui.label(
                RichText::new(
                    text(Text::Matches).replace("{percent}", &format!("{:.0}", matching * 100.0)),
                )
                .color(theme.muted),
            );
        }
        if ui.button(text(Text::Clear)).clicked() {
            self.settings.picked = None;
        }
    }

    fn palette(&mut self, ui: &mut Ui, theme: Theme, frame: Option<&StudyFrame>) {
        ui.heading(text(Text::KeyColors));
        ui.add(egui::Slider::new(&mut self.settings.color_count, 3..=12).text(text(Text::Colors)));
        if !self.settings.extract_colors {
            if ui.button(text(Text::FindColors)).clicked() {
                self.settings.extract_colors = true;
            }
            return;
        }
        if let Some(frame) = frame {
            if frame.palette.is_empty() {
                ui.label(RichText::new(text(Text::NoPixels)).color(theme.muted));
            }
            ui.horizontal_wrapped(|ui| {
                for color in frame.palette.iter() {
                    let [r, g, b] = color.rgb;
                    let label = format!("{:.0}%", color.share * 100.0);
                    if ui
                        .add(swatch_button(&label, color.rgb))
                        .on_hover_text(format!("#{r:02X}{g:02X}{b:02X} · {label}"))
                        .clicked()
                    {
                        self.settings.picked = Some(color.rgb);
                    }
                }
            });
        }
    }

    fn paint_mix(&mut self, ui: &mut Ui, theme: Theme, frame: Option<&StudyFrame>) {
        ui.heading(text(Text::PaintMix));
        ui.collapsing(text(Text::PaintPalette), |ui| {
            ui.visuals_mut().disabled_alpha = 1.0;
            for (index, pigment) in paint::PIGMENTS.iter().enumerate() {
                let bit = 1 << index;
                let selected = self.settings.own_paints & bit != 0;
                let label = format!("{} · {}", pigment.name, pigment.code);
                let marker = egui::IdSalt::new("selected-pigment");
                let button = swatch_button(&label, pigment.rgb)
                    .selected(selected)
                    .right_text(egui::Atom::custom(marker, vec2(10.0, 10.0)));
                let enabled = !selected || self.settings.own_paints.count_ones() > 2;
                let response = ui.add_enabled_ui(enabled, |ui| button.atom_ui(ui)).inner;
                if selected && let Some(rect) = response.rect(marker) {
                    let mid = rect.center();
                    ui.painter().add(egui::Shape::line(
                        vec![
                            mid + vec2(-4.0, 0.0),
                            mid + vec2(-1.0, 3.0),
                            mid + vec2(4.0, -3.0),
                        ],
                        Stroke::new(1.5, swatch_ink(pigment.rgb)),
                    ));
                }
                if response.response.clicked() {
                    self.settings.own_paints ^= bit;
                }
            }
        });
        let Some(target) = self.settings.picked else {
            ui.label(RichText::new(text(Text::PickTarget)).color(theme.muted));
            return;
        };
        if let Some(frame) = frame {
            for recipe in frame.recipes.iter() {
                ui.horizontal_wrapped(|ui| {
                    swatch(ui, recipe.rgb);
                    let parts = recipe
                        .parts()
                        .into_iter()
                        .map(|(id, count)| format!("{count} × {}", paint::PIGMENTS[id].name))
                        .collect::<Vec<_>>()
                        .join(" + ");
                    ui.label(parts);
                    ui.label(RichText::new(format!("ΔE {:.1}", recipe.delta)).color(theme.muted));
                });
            }
        }
        ui.label(text(Text::CompareMix));
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.mix_hex)
                    .hint_text("#A86B4C")
                    .char_limit(7)
                    .desired_width(78.0),
            );
            if ui.button(text(Text::UsePicked)).clicked() {
                let [r, g, b] = target;
                self.mix_hex = format!("#{r:02X}{g:02X}{b:02X}");
            }
        });
        if let Some(rgb) = paint::parse_hex(&self.mix_hex) {
            let guidance = paint::compare(rgb, target, self.settings.own_paints);
            ui.horizontal_wrapped(|ui| {
                swatch(ui, rgb);
                ui.label(format!("{} · ΔE {:.1}", guidance.direction, guidance.delta));
            });
            if let Some(pigment) = guidance.pigment {
                ui.label(text(Text::TryPaint).replace("{paint}", paint::PIGMENTS[pigment].name));
            }
        } else if !self.mix_hex.is_empty() {
            ui.label(RichText::new(text(Text::HexHelp)).color(theme.muted));
        }
        ui.label(
            RichText::new(text(Text::MixHint))
                .small()
                .color(theme.muted),
        );
    }

    fn values(&mut self, ui: &mut Ui, theme: Theme, frame: Option<&StudyFrame>) {
        ui.label(RichText::new(text(Text::ValuesHint)).color(theme.muted));
        if ui
            .add(egui::Slider::new(&mut self.settings.levels, 2..=9).text(text(Text::Steps)))
            .changed()
        {
            self.settings.highlighted = 0;
        }
        ui.add(
            egui::Slider::new(&mut self.settings.brightness, -50..=50).text(text(Text::Brightness)),
        );
        ui.checkbox(&mut self.settings.show_hue, text(Text::Hue));
        if let Some(frame) =
            frame.filter(|frame| frame.values.len() == usize::from(self.settings.levels))
        {
            ui.label(text(Text::Highlight));
            ui.horizontal_wrapped(|ui| {
                for (index, tone) in frame.values.iter().enumerate() {
                    let [r, g, b] = tone.rgb;
                    let selected = self.settings.highlighted & (1 << index) != 0;
                    let fill = Color32::from_rgb(r, g, b);
                    let foreground = if r < 128 {
                        Color32::WHITE
                    } else {
                        Color32::BLACK
                    };
                    let label = RichText::new(format!("{}", index + 1)).color(foreground);
                    let button = egui::Button::new(label).fill(fill).stroke(Stroke::new(
                        if selected { 2.0 } else { 1.0 },
                        if selected { theme.accent } else { theme.border },
                    ));
                    if ui
                        .add(button)
                        .on_hover_text(
                            text(Text::ToneShare)
                                .replace("{step}", &(index + 1).to_string())
                                .replace("{percent}", &format!("{:.0}", tone.share * 100.0)),
                        )
                        .clicked()
                    {
                        self.settings.highlighted ^= 1 << index;
                    }
                }
            });
        }
    }

    fn grid(&mut self, ui: &mut Ui) {
        let grid = &mut self.settings.grid;
        ui.checkbox(&mut grid.visible, text(Text::Grid));
        if !grid.visible {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (shape, label) in [
                (GridShape::Even, text(Text::Even)),
                (GridShape::Golden, text(Text::Golden)),
                (GridShape::Square, text(Text::Square)),
            ] {
                ui.selectable_value(&mut grid.shape, shape, label);
            }
        });
        ui.add_enabled_ui(grid.shape != GridShape::Golden, |ui| {
            ui.horizontal_wrapped(|ui| {
                for count in [2, 3, 4, 6, 8] {
                    ui.selectable_value(&mut grid.cells, count, count.to_string());
                }
            });
        });
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut grid.ink);
            ui.label(text(Text::LineColor));
        });
        ui.checkbox(&mut grid.diagonals, text(Text::Diagonals));
    }
}

fn swatch(ui: &mut Ui, [r, g, b]: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 4.0, Color32::from_rgb(r, g, b));
}

fn swatch_button(label: &str, [r, g, b]: [u8; 3]) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_owned()).color(swatch_ink([r, g, b])))
        .fill(Color32::from_rgb(r, g, b))
}

fn swatch_ink([r, g, b]: [u8; 3]) -> Color32 {
    let luminance = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    if luminance < 0.179 {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

fn hue_name(rgb: [u8; 3], hue: f32) -> &'static str {
    let [min, _, max] = {
        let mut channels = rgb;
        channels.sort_unstable();
        channels
    };
    if f32::from(max - min) < f32::from(max) * 0.1 || max == 0 {
        return choose("Gray", "Серый");
    }
    match hue {
        h if !(15.0..345.0).contains(&h) => choose("Red", "Красный"),
        h if h < 45.0 => choose("Orange", "Оранжевый"),
        h if h < 70.0 => choose("Yellow", "Жёлтый"),
        h if h < 150.0 => choose("Green", "Зелёный"),
        h if h < 190.0 => choose("Cyan", "Голубой"),
        h if h < 260.0 => choose("Blue", "Синий"),
        h if h < 290.0 => choose("Violet", "Фиолетовый"),
        _ => choose("Magenta", "Пурпурный"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_palette_shows_pigment_colors_and_marks_selection() {
        let ctx = egui::Context::default();
        Theme::setup(&ctx);
        let mut panel = StudyPanel::default();
        panel.settings.own_paints = 0b11;
        ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(1054.0, 1400.0));
        let input = egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            Theme::LIGHT.apply(&ctx, false);
            panel.show(ui, Theme::LIGHT, &RgbaImage::new(16, 16), None, false);
        });
        output.textures_delta.clear();
        for pigment in &paint::PIGMENTS {
            let [r, g, b] = pigment.rgb;
            let fill = Color32::from_rgb(r, g, b);
            assert!(
                output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == fill
                        && shape.clip_rect.contains_rect(rect.rect)
                        && rect.rect.right() <= viewport.right() - 16.0)
                }),
                "missing or clipped swatch for {}",
                pigment.name
            );
            let label = format!("{} · {}", pigment.name, pigment.code);
            assert!(
                output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label
                        && text.galley.rows.len() == 1)
                }),
                "missing or wrapped label {label}"
            );
        }
        assert_eq!(output.shapes.iter().filter(|shape| {
            matches!(&shape.shape, egui::Shape::Path(path) if !path.closed && path.points.len() == 3)
        }).count(), 2);
    }

    #[test]
    fn expanded_palette_does_not_cover_color_controls() {
        let ctx = egui::Context::default();
        Theme::setup(&ctx);
        ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
        let mut panel = StudyPanel::default();
        let source = RgbaImage::new(16, 16);
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(1160.0, 701.0));
        let input = egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            panel.show(ui, Theme::LIGHT, &source, None, false);
        });
        let key_colors = output.shapes.iter().enumerate().find_map(|(index, entry)| {
            match &entry.shape {
                egui::Shape::Text(shape) if shape.galley.text() == text(Text::KeyColors) => {
                    Some((index, shape.pos))
                }
                _ => None,
            }
        });
        let covered = key_colors.is_some_and(|(index, position)| {
            output.shapes[index + 1..].iter().any(|entry| {
                matches!(&entry.shape, egui::Shape::Rect(rect) if rect.fill == Theme::LIGHT.canvas && rect.rect.contains(position))
            })
        });
        output.textures_delta.clear();
        assert!(key_colors.is_some(), "color controls missing");
        assert!(!covered, "central panel covers the color controls");
    }
}
