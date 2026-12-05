// SPDX-License-Identifier: GPL-3.0-or-later
use eframe::egui::{
    self, Color32, Context, FontData, FontFamily, FontId, RichText, Stroke, TextStyle,
};

#[derive(Clone, Copy)]
pub struct Theme {
    pub canvas: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub stage: Color32,
    pub stage_matte: Color32,
    pub prism_warm: Color32,
    pub prism_cool: Color32,
    pub danger: Color32,
}

impl Theme {
    pub const DARK: Self = Self {
        canvas: Color32::from_rgb(21, 22, 33),
        surface: Color32::from_rgb(30, 32, 48),
        raised: Color32::from_rgb(40, 43, 64),
        hover: Color32::from_rgb(53, 57, 81),
        selected: Color32::from_rgb(52, 48, 85),
        border: Color32::from_rgb(59, 62, 86),
        text: Color32::from_rgb(241, 240, 250),
        muted: Color32::from_rgb(176, 180, 203),
        accent: Color32::from_rgb(180, 164, 255),
        accent_text: Color32::from_rgb(194, 181, 255),
        on_accent: Color32::from_rgb(30, 24, 56),
        stage: Color32::from_gray(25),
        stage_matte: Color32::from_gray(48),
        prism_warm: Color32::from_rgb(255, 187, 158),
        prism_cool: Color32::from_rgb(141, 202, 255),
        danger: Color32::from_rgb(255, 157, 187),
    };
    pub const LIGHT: Self = Self {
        canvas: Color32::from_rgb(243, 244, 250),
        surface: Color32::from_rgb(255, 255, 255),
        raised: Color32::from_rgb(236, 238, 247),
        hover: Color32::from_rgb(225, 228, 242),
        selected: Color32::from_rgb(232, 225, 254),
        border: Color32::from_rgb(204, 208, 226),
        text: Color32::from_rgb(32, 34, 57),
        muted: Color32::from_rgb(86, 93, 120),
        accent: Color32::from_rgb(97, 69, 191),
        accent_text: Color32::from_rgb(83, 55, 172),
        on_accent: Color32::from_rgb(255, 255, 255),
        stage: Color32::from_gray(235),
        stage_matte: Color32::from_gray(216),
        prism_warm: Color32::from_rgb(155, 69, 46),
        prism_cool: Color32::from_rgb(36, 93, 156),
        danger: Color32::from_rgb(165, 48, 89),
    };

    pub fn heading(self, text: &str, size: f32) -> RichText {
        RichText::new(text)
            .font(FontId::new(size, FontFamily::Name("Bricolage".into())))
            .color(self.text)
    }

    pub fn setup(ctx: &Context) {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "Noto Sans".into(),
            FontData::from_static(include_bytes!("../assets/fonts/NotoSans-Regular.ttf")).into(),
        );
        fonts.font_data.insert(
            "Bricolage".into(),
            FontData::from_static(include_bytes!(
                "../assets/fonts/BricolageGrotesque-Bold.ttf"
            ))
            .into(),
        );
        if let Some(proportional) = fonts.families.get_mut(&FontFamily::Proportional) {
            proportional.insert(0, "Noto Sans".into());
        }
        fonts.families.insert(
            FontFamily::Name("Bricolage".into()),
            vec!["Bricolage".into(), "Noto Sans".into()],
        );
        ctx.set_fonts(fonts);
    }

    pub fn apply(self, ctx: &Context, dark: bool) {
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.override_text_color = Some(self.text);
        visuals.panel_fill = self.canvas;
        visuals.window_fill = self.surface;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = 12.into();
        visuals.menu_corner_radius = 12.into();
        visuals.extreme_bg_color = self.stage;
        visuals.faint_bg_color = self.raised;
        visuals.selection.bg_fill = self.selected;
        visuals.selection.stroke.color = self.text;
        visuals.hyperlink_color = self.accent_text;
        visuals.error_fg_color = self.danger;
        for (widget, bg, fg) in [
            (
                &mut visuals.widgets.noninteractive,
                self.surface,
                self.muted,
            ),
            (&mut visuals.widgets.inactive, self.raised, self.text),
            (&mut visuals.widgets.hovered, self.hover, self.text),
            (&mut visuals.widgets.active, self.hover, self.text),
            (&mut visuals.widgets.open, self.hover, self.text),
        ] {
            widget.bg_fill = bg;
            widget.weak_bg_fill = bg;
            widget.bg_stroke = Stroke::new(1.0, self.border);
            widget.fg_stroke = Stroke::new(1.0, fg);
            widget.corner_radius = 9.into();
        }
        visuals.widgets.active.bg_stroke = Stroke::new(1.5, self.accent_text);
        let theme = if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(theme);
        ctx.style_mut_of(theme, |style| {
            style.visuals = visuals;
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size.y = 34.0;
            style.spacing.scroll = egui::style::ScrollStyle::solid();
            style.text_styles.insert(
                TextStyle::Heading,
                FontId::new(24.0, FontFamily::Name("Bricolage".into())),
            );
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(14.0));
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(14.0));
        });
    }
}
