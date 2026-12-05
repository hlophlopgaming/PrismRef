// SPDX-License-Identifier: GPL-3.0-or-later
use crate::locale::{Text, text};
use crate::{drawing, paint, simplify};
use image::{Pixel, Rgba, RgbaImage};
use std::sync::Arc;

pub const PREVIEW_SIDE: u32 = 768;
const GOLD: [u8; 3] = [255, 215, 0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Original,
    Values,
    Simplify,
    Notan,
    Temperature,
    Drawing,
}

impl Mode {
    pub const ALL: [Self; 6] = [
        Self::Original,
        Self::Values,
        Self::Simplify,
        Self::Notan,
        Self::Temperature,
        Self::Drawing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => text(Text::Original),
            Self::Values => text(Text::Values),
            Self::Simplify => text(Text::Simplify),
            Self::Notan => text(Text::Notan),
            Self::Temperature => text(Text::Temperature),
            Self::Drawing => text(Text::Drawing),
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Values => "values",
            Self::Simplify => "simplify",
            Self::Notan => "notan",
            Self::Temperature => "temperature",
            Self::Drawing => "drawing",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GridShape {
    #[default]
    Even,
    Golden,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Grid {
    pub visible: bool,
    pub shape: GridShape,
    pub cells: u32,
    pub diagonals: bool,
    pub ink: [u8; 3],
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            visible: false,
            shape: GridShape::Even,
            cells: 3,
            diagonals: true,
            ink: [214, 57, 57],
        }
    }
}

impl Grid {
    fn lines(self, width: u32, height: u32) -> Vec<([f32; 2], [f32; 2], u8)> {
        fn divisions(shape: GridShape, cells: u32, side: u32, short: u32) -> Vec<f32> {
            match shape {
                GridShape::Even => (1..cells).map(|i| i as f32 / cells as f32).collect(),
                GridShape::Golden => vec![0.381_966, 0.618_034],
                GridShape::Square => {
                    let step = short as f32 / cells as f32;
                    let side = side as f32;
                    // A very thin crop can contain thousands of sub-pixel cells.
                    let step = step.max(1.0);
                    let start = (side % step) / 2.0;
                    (0..=(side / step) as u32)
                        .map(|i| start + i as f32 * step)
                        .filter(|&x| x > 0.5 && x < side - 0.5)
                        .map(|x| x / side)
                        .collect()
                }
            }
        }
        let short = width.min(height);
        let mut lines: Vec<_> = divisions(self.shape, self.cells, width, short)
            .into_iter()
            .map(|x| ([x, 0.0], [x, 1.0], 217))
            .chain(
                divisions(self.shape, self.cells, height, short)
                    .into_iter()
                    .map(|y| ([0.0, y], [1.0, y], 217)),
            )
            .collect();
        if self.diagonals {
            lines.extend([([0.0, 0.0], [1.0, 1.0], 128), ([1.0, 0.0], [0.0, 1.0], 128)]);
        }
        lines
    }

    pub fn draw(self, output: &mut RgbaImage) {
        if !self.visible {
            return;
        }
        let (width, height) = output.dimensions();
        let max_x = width.saturating_sub(1) as f32;
        let max_y = height.saturating_sub(1) as f32;
        let [r, g, b] = self.ink;
        for (start, end, opacity) in self.lines(width, height) {
            let x = start[0] * max_x;
            let y = start[1] * max_y;
            let dx = end[0] * max_x - x;
            let dy = end[1] * max_y - y;
            let steps = dx.abs().max(dy.abs()).ceil() as u32;
            for i in 0..=steps {
                let f = i as f32 / steps.max(1) as f32;
                let pixel =
                    output.get_pixel_mut((x + f * dx).round() as u32, (y + f * dy).round() as u32);
                pixel.blend(&Rgba([r, g, b, opacity]));
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    pub smoothing: u8,
    pub levels: u8,
    pub brightness: i16,
    pub show_hue: bool,
    pub highlighted: u16,
    pub notan_balance: i8,
    pub invert_notan: bool,
    pub temperature_balance: i8,
    pub similarity: u8,
    pub picked: Option<[u8; 3]>,
    pub grid: Grid,
    pub drawing_style: drawing::Style,
    pub simplify_method: simplify::Method,
    pub detail: u8,
    pub extract_colors: bool,
    pub color_count: u8,
    pub own_paints: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Original,
            smoothing: 0,
            levels: 5,
            brightness: 0,
            show_hue: false,
            highlighted: 0,
            notan_balance: 0,
            invert_notan: false,
            temperature_balance: 0,
            similarity: 12,
            picked: None,
            grid: Grid::default(),
            drawing_style: drawing::Style::default(),
            simplify_method: simplify::Method::default(),
            detail: 5,
            extract_colors: false,
            color_count: 6,
            own_paints: paint::DEFAULT_PALETTE,
        }
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Preferences {
    grid: Grid,
    own_paints: u32,
}

impl Settings {
    pub fn preferences(self) -> Preferences {
        Preferences {
            grid: Grid {
                visible: false,
                ..self.grid
            },
            own_paints: self.own_paints,
        }
    }

    pub fn apply_preferences(&mut self, preferences: Preferences) {
        if [2, 3, 4, 6, 8].contains(&preferences.grid.cells) {
            self.grid = Grid {
                visible: false,
                ..preferences.grid
            };
        }
        let paints = preferences.own_paints & ((1 << paint::PIGMENTS.len()) - 1);
        if paints.count_ones() >= 2 {
            self.own_paints = paints;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

pub fn linear(v: u8) -> f32 {
    let v = f64::from(v) / 255.0;
    let linear = if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    };
    linear as f32
}

pub fn gamma(v: f32) -> u8 {
    let v = if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    channel(v * 255.0)
}

fn channel(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

impl Lab {
    pub fn from_rgb(rgb: [u8; 3]) -> Self {
        Self::from_linear(rgb.map(linear))
    }

    fn from_linear([r, g, b]: [f32; 3]) -> Self {
        fn f(t: f64) -> f64 {
            if t > 216.0 / 24389.0 {
                t.cbrt()
            } else {
                (t * (24389.0 / 27.0) + 16.0) / 116.0
            }
        }
        let [r, g, b] = [r, g, b].map(f64::from);
        let x = f((0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.95047);
        let y = f(0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b);
        let z = f((0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b) / 1.08883);
        Self {
            l: (116.0 * y - 16.0) as f32,
            a: (500.0 * (x - y)) as f32,
            b: (200.0 * (y - z)) as f32,
        }
    }

    fn rgb(self) -> [u8; 3] {
        fn f(t: f32) -> f32 {
            let cube = t.powi(3);
            if cube > 216.0 / 24389.0 {
                cube
            } else {
                (116.0 * t - 16.0) / (24389.0 / 27.0)
            }
        }
        let y = (self.l + 16.0) / 116.0;
        let x = f(y + self.a / 500.0) * 0.95047;
        let z = f(y - self.b / 200.0) * 1.08883;
        let y = f(y);
        [
            gamma(3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z),
            gamma(-0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z),
            gamma(0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z),
        ]
    }

    pub fn distance_squared(self, other: Self) -> f32 {
        (self.l - other.l).powi(2) + (self.a - other.a).powi(2) + (self.b - other.b).powi(2)
    }

    pub fn warmth(self) -> f32 {
        (self.a + self.b) / 2.0
    }
}

pub fn hsl(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| f32::from(v) / 255.0);
    let lo = r.min(g).min(b);
    let hi = r.max(g).max(b);
    let l = (hi + lo) / 2.0;
    let delta = hi - lo;
    if delta == 0.0 {
        return [0.0, 0.0, l];
    }
    let h = if hi == r {
        (g - b) / delta
    } else if hi == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    [
        (60.0 * h).rem_euclid(360.0),
        delta / (1.0 - (2.0 * l - 1.0).abs()),
        l,
    ]
}

fn gray(lightness: f32) -> [u8; 3] {
    let lab = Lab {
        l: lightness,
        a: 0.0,
        b: 0.0,
    };
    [lab.rgb()[0]; 3]
}

fn mix(a: [u8; 3], b: [u8; 3], weight: f32) -> [u8; 3] {
    std::array::from_fn(|i| channel(f32::from(a[i]) * (1.0 - weight) + f32::from(b[i]) * weight))
}

pub fn smooth(image: &RgbaImage, radius: u8) -> RgbaImage {
    let (width, height) = image.dimensions();
    let radius = i32::from(radius);
    let sigma = 0.3 * (radius - 1) as f32 + 0.8;
    let mut weights = (-radius..=radius)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect::<Vec<_>>();
    let total: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|w| *w /= total);
    // Premultiplication keeps hidden RGB out of neighboring visible pixels.
    let mut horizontal = vec![[0.0; 4]; (width * height) as usize];
    for (x, y, _) in image.enumerate_pixels() {
        let mut sum = [0.0; 4];
        for (offset, weight) in (-radius..=radius).zip(&weights) {
            let [r, g, b, a] = image
                .get_pixel((x as i32 + offset).clamp(0, width as i32 - 1) as u32, y)
                .0;
            let alpha = f32::from(a) / 255.0;
            let pixel = [
                f32::from(r) * alpha,
                f32::from(g) * alpha,
                f32::from(b) * alpha,
                f32::from(a),
            ];
            for (s, p) in sum.iter_mut().zip(pixel) {
                *s += p * weight;
            }
        }
        horizontal[(y * width + x) as usize] = sum;
    }
    RgbaImage::from_fn(width, height, |x, y| {
        let original = *image.get_pixel(x, y);
        if original[3] == 0 {
            return original;
        }
        let mut sum = [0.0; 4];
        for (offset, weight) in (-radius..=radius).zip(&weights) {
            let y = (y as i32 + offset).clamp(0, height as i32 - 1) as u32;
            for (s, p) in sum.iter_mut().zip(horizontal[(y * width + x) as usize]) {
                *s += p * weight;
            }
        }
        let [r, g, b, a] = sum;
        Rgba([
            channel(r * 255.0 / a),
            channel(g * 255.0 / a),
            channel(b * 255.0 / a),
            original[3],
        ])
    })
}

pub struct Prepared {
    pub radius: u8,
    blurred: Option<RgbaImage>,
    pub lab: Vec<Lab>,
}

impl Prepared {
    pub fn new(source: &RgbaImage, radius: u8) -> Self {
        let blurred = (radius > 0).then(|| smooth(source, radius));
        let table: [f32; 256] = std::array::from_fn(|i| linear(i as u8));
        let lab = blurred
            .as_ref()
            .unwrap_or(source)
            .pixels()
            .map(|p| Lab::from_linear([p[0], p[1], p[2]].map(|r| table[r as usize])))
            .collect();
        Self {
            radius,
            blurred,
            lab,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub rgb: [u8; 3],
    pub share: f32,
}

pub struct StudyFrame {
    pub image: RgbaImage,
    pub values: Vec<Tone>,
    pub matching: Option<f32>,
    pub palette: Arc<[Tone]>,
    pub recipes: Arc<[paint::Recipe]>,
}

impl StudyFrame {
    pub fn plain(image: RgbaImage) -> Self {
        Self {
            image,
            values: Vec::new(),
            matching: None,
            palette: Arc::default(),
            recipes: Arc::default(),
        }
    }
}

fn median(source: &RgbaImage, lab: &[Lab]) -> f32 {
    let mut histogram = [0u32; 1001];
    let mut visible = 0u32;
    for (pixel, lab) in source.pixels().zip(lab) {
        if pixel[3] != 0 {
            histogram[(lab.l.clamp(0.0, 100.0) * 10.0).round() as usize] += 1;
            visible += 1;
        }
    }
    let mut count = 0;
    for (bin, n) in histogram.into_iter().enumerate() {
        count += n;
        if count >= visible.div_ceil(2) {
            return (bin as f32 - 0.5) / 10.0;
        }
    }
    50.0
}

pub fn render(
    source: &RgbaImage,
    settings: Settings,
    prepared: &mut Option<Prepared>,
) -> StudyFrame {
    if settings.mode == Mode::Original && settings.picked.is_none() {
        let mut image = source.clone();
        settings.grid.draw(&mut image);
        return StudyFrame::plain(image);
    }
    let radius = if settings.mode == Mode::Original {
        0
    } else {
        settings.smoothing
    };
    if prepared.as_ref().is_none_or(|p| p.radius != radius) {
        *prepared = Some(Prepared::new(source, radius));
    }
    let Some(prepared) = prepared.as_ref() else {
        unreachable!("prepared immediately above")
    };
    let input = prepared.blurred.as_ref().unwrap_or(source);
    if settings.mode == Mode::Simplify {
        let mut image = simplify::render(
            input,
            &prepared.lab,
            settings.simplify_method,
            settings.detail,
        );
        settings.grid.draw(&mut image);
        return StudyFrame::plain(image);
    }
    let counts = &mut [0u32; 9];
    let levels = usize::from(settings.levels);
    let thresholds = 100.0 / f32::from(settings.levels);
    let shades = (0..levels)
        .map(|i| gray((i as f32 + 0.5) * thresholds))
        .collect::<Vec<_>>();
    let target = settings.picked.map(Lab::from_rgb);
    let tolerance = (0.5 + 19.5 * (f32::from(settings.similarity) / 50.0).powf(3.7)).powi(2);
    let threshold = if settings.mode == Mode::Notan {
        (median(input, &prepared.lab) + 2.0 * f32::from(settings.notan_balance)).clamp(0.5, 99.5)
    } else {
        0.0
    };
    let mut output = RgbaImage::new(input.width(), input.height());
    let mut visible = 0u32;
    let mut hits = 0u32;
    for ((pixel, &lab), out) in input.pixels().zip(&prepared.lab).zip(output.pixels_mut()) {
        let [r, g, b, alpha] = pixel.0;
        if alpha == 0 {
            *out = *pixel;
            continue;
        }
        visible += 1;
        let rgb = match settings.mode {
            Mode::Original => {
                if target.is_some_and(|target| lab.distance_squared(target) <= tolerance) {
                    hits += 1;
                    mix([r, g, b], GOLD, 140.0 / 255.0)
                } else {
                    let y =
                        channel(0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b))
                            .min(180);
                    mix([r, g, b], [y; 3], 150.0 / 255.0)
                }
            }
            Mode::Values => {
                let i = (((lab.l + f32::from(settings.brightness)).clamp(0.0, 100.0) / thresholds)
                    as usize)
                    .min(levels - 1);
                counts[i] += 1;
                let rgb = if settings.show_hue {
                    Lab {
                        l: (i as f32 + 0.5) * thresholds,
                        ..lab
                    }
                    .rgb()
                } else {
                    shades[i]
                };
                if settings.highlighted & (1 << i) != 0 {
                    mix(rgb, GOLD, 140.0 / 255.0)
                } else {
                    rgb
                }
            }
            Mode::Notan => {
                [if (lab.l >= threshold) != settings.invert_notan {
                    255
                } else {
                    0
                }; 3]
            }
            Mode::Drawing | Mode::Simplify => unreachable!("these modes render a whole frame"),
            Mode::Temperature => {
                let warmth = lab.warmth() - f32::from(settings.temperature_balance);
                let base = gray(lab.l);
                if warmth.abs() < 3.0 {
                    base
                } else {
                    let tint = if warmth > 0.0 {
                        [255, 140, 0]
                    } else {
                        [40, 110, 255]
                    };
                    mix(base, tint, (warmth.abs() / 30.0).clamp(0.3, 1.0))
                }
            }
        };
        *out = Rgba([rgb[0], rgb[1], rgb[2], alpha]);
    }
    settings.grid.draw(&mut output);
    let share = |n: u32| n as f32 / visible.max(1) as f32;
    let values = if settings.mode == Mode::Values {
        shades
            .into_iter()
            .zip(*counts)
            .map(|(rgb, count)| Tone {
                rgb,
                share: share(count),
            })
            .collect()
    } else {
        Vec::new()
    };
    StudyFrame {
        image: output,
        values,
        matching: (settings.mode == Mode::Original && target.is_some()).then(|| share(hits)),
        palette: Arc::default(),
        recipes: Arc::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn study_modes_keep_alpha_and_ignore_invisible_pixels() {
        let source = RgbaImage::from_fn(4, 1, |x, _| {
            Rgba(
                [
                    [0, 0, 0, 255],
                    [128, 128, 128, 255],
                    [255, 255, 255, 255],
                    [255, 0, 0, 0],
                ][x as usize],
            )
        });
        let mut cache = None;
        let mut settings = Settings {
            mode: Mode::Values,
            ..Default::default()
        };
        let values = render(&source, settings, &mut cache);
        assert_eq!(
            values.values.iter().map(|tone| tone.share).sum::<f32>(),
            1.0
        );
        assert_eq!(values.image.get_pixel(3, 0)[3], 0);
        settings.mode = Mode::Notan;
        let notan = render(&source, settings, &mut cache);
        assert_eq!(
            notan
                .image
                .pixels()
                .map(|p| p[0])
                .take(3)
                .collect::<Vec<_>>(),
            [0, 255, 255]
        );
        settings.invert_notan = true;
        let inverted = render(&source, settings, &mut cache);
        assert_eq!(
            inverted
                .image
                .pixels()
                .map(|p| p[0])
                .take(3)
                .collect::<Vec<_>>(),
            [255, 0, 0]
        );
        settings.mode = Mode::Original;
        settings.picked = Some([0; 3]);
        assert_eq!(
            render(&source, settings, &mut cache).matching,
            Some(1.0 / 3.0)
        );
    }

    #[test]
    fn smoothing_keeps_alpha_and_ignores_hidden_rgb() {
        let source = RgbaImage::from_raw(2, 1, vec![0, 255, 0, 0, 200, 50, 20, 128]).unwrap();
        let blurred = smooth(&source, 5);
        assert_eq!(blurred.get_pixel(0, 0)[3], 0);
        assert_eq!(blurred.get_pixel(1, 0).0, [200, 50, 20, 128]);
    }

    #[test]
    fn persisted_settings_accept_only_valid_grids_and_paints() {
        let mut settings = Settings::default();
        let bad = Preferences {
            grid: Grid {
                cells: 0,
                ..Default::default()
            },
            own_paints: u32::MAX << 20,
        };
        settings.apply_preferences(bad);
        assert_eq!(settings.grid, Grid::default());
        assert_eq!(settings.own_paints, paint::DEFAULT_PALETTE);
        let good = Preferences {
            grid: Grid {
                visible: true,
                cells: 8,
                ..Default::default()
            },
            own_paints: 3,
        };
        settings.apply_preferences(good);
        assert_eq!(settings.grid.cells, 8);
        assert!(!settings.grid.visible);
        assert_eq!(settings.own_paints, 3);
    }

    #[test]
    fn temperature_separates_red_and_blue_and_keeps_gray() {
        let source = RgbaImage::from_raw(
            3,
            1,
            vec![128, 128, 128, 255, 230, 32, 20, 255, 20, 40, 220, 255],
        )
        .unwrap();
        let frame = render(
            &source,
            Settings {
                mode: Mode::Temperature,
                ..Default::default()
            },
            &mut None,
        );
        assert_eq!(frame.image.get_pixel(0, 0).0, [128, 128, 128, 255]);
        assert!(frame.image.get_pixel(1, 0)[0] > frame.image.get_pixel(1, 0)[2]);
        assert!(frame.image.get_pixel(2, 0)[0] < frame.image.get_pixel(2, 0)[2]);
    }
}
