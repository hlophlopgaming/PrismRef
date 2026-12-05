// SPDX-License-Identifier: GPL-3.0-or-later
use eframe::egui::{
    self, Color32, Context, FontData, FontFamily, FontId, RichText, Stroke, TextStyle,
};

// Colors and typefaces from mothRef's moth-ui theme.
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
        canvas: Color32::from_rgb(32, 34, 32),
        surface: Color32::from_rgb(39, 42, 39),
        raised: Color32::from_rgb(47, 51, 47),
        hover: Color32::from_rgb(59, 65, 58),
        selected: Color32::from_rgb(65, 76, 57),
        border: Color32::from_rgb(69, 75, 67),
        text: Color32::from_rgb(232, 228, 214),
        muted: Color32::from_rgb(176, 182, 170),
        accent: Color32::from_rgb(166, 196, 122),
        accent_text: Color32::from_rgb(166, 196, 122),
        on_accent: Color32::from_rgb(26, 26, 26),
        stage: Color32::from_gray(25),
        stage_matte: Color32::from_gray(48),
        prism_warm: Color32::from_rgb(224, 180, 108),
        prism_cool: Color32::from_rgb(143, 184, 222),
        danger: Color32::from_rgb(229, 143, 174),
    };
    pub const LIGHT: Self = Self {
        canvas: Color32::from_rgb(243, 239, 228),
        surface: Color32::from_rgb(249, 247, 240),
        raised: Color32::from_rgb(233, 228, 216),
        hover: Color32::from_rgb(225, 222, 209),
        selected: Color32::from_rgb(218, 228, 202),
        border: Color32::from_rgb(214, 209, 195),
        text: Color32::from_rgb(35, 36, 31),
        muted: Color32::from_rgb(96, 101, 90),
        accent: Color32::from_rgb(166, 196, 122),
        accent_text: Color32::from_rgb(65, 90, 30),
        on_accent: Color32::from_rgb(35, 36, 31),
        stage: Color32::from_gray(235),
        stage_matte: Color32::from_gray(216),
        prism_warm: Color32::from_rgb(157, 101, 30),
        prism_cool: Color32::from_rgb(53, 105, 154),
        danger: Color32::from_rgb(141, 51, 84),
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
            widget.corner_radius = 7.into();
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
            style.spacing.button_padding = egui::vec2(11.0, 5.0);
            style.spacing.interact_size.y = 31.0;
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
