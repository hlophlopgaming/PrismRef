// SPDX-License-Identifier: GPL-3.0-or-later
use image::{
    Rgba, RgbaImage,
    imageops::{self, FilterType},
};
#[cfg(not(target_arch = "wasm32"))]
use ort::{environment::Environment, session::Session, value::Tensor};
use std::error::Error;
#[cfg(not(target_arch = "wasm32"))]
use std::{path::Path, thread};

type Fallible<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Selects one Informative Drawings generator.
pub enum Style {
    #[default]
    /// Keeps contours and sketch-like detail.
    Sketch,
    /// Emphasizes major edges.
    Contours,
}

impl Style {
    /// Suggested filename when looking for this generator on disk.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Sketch => "opensketch.onnx",
            Self::Contours => "contour.onnx",
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct Drawing {
    environment: Option<Environment>,
    sessions: [Option<Session>; 2],
    results: [Option<RgbaImage>; 2],
}

#[cfg(not(target_arch = "wasm32"))]
impl Drawing {
    pub fn reset_source(&mut self) {
        self.results = [None, None];
    }

    pub fn load(&mut self, style: Style, path: &Path) -> Fallible<()> {
        let info = path.metadata()?;
        if !info.is_file() || info.len() > 64 * 1024 * 1024 {
            return Err("Choose an ONNX generator file under 64 MiB".into());
        }
        if self.environment.is_none() {
            self.environment = Some(
                ort::init()
                    .with_name("PrismRef")
                    .with_telemetry(false)
                    .build()?,
            );
        }
        let environment = self.environment.as_ref().expect("initialized above");
        let threads = thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let session = Session::builder(environment)?
            .with_intra_threads(threads)?
            .commit_from_file(path)?;
        if session.inputs().len() != 1 || session.outputs().len() != 1 {
            return Err(
                "Expected an Informative Drawings model with one input and one output".into(),
            );
        }
        self.sessions[style as usize] = Some(session);
        self.results[style as usize] = None;
        Ok(())
    }

    pub fn render(&mut self, input: &RgbaImage, style: Style) -> Fallible<RgbaImage> {
        let index = style as usize;
        if let Some(image) = &self.results[index] {
            return Ok(image.clone());
        }
        if self.sessions[index].is_none() {
            let model = model_paths(style.file_name()).find(|path| path.is_file());
            let model = model.ok_or_else(|| {
                format!(
                    "Model missing. Choose an ONNX model or place {} in models/.",
                    style.file_name()
                )
            })?;
            self.load(style, &model)?;
        }

        let DrawingInput {
            width,
            height,
            values,
        } = DrawingInput::new(input);
        let tensor = Tensor::from_array(([1, 3, height as usize, width as usize], values))?;
        let session = self.sessions[index].as_mut().expect("loaded above");
        let output = session.run(ort::inputs![tensor])?;
        let (shape, lines) = output[0].try_extract_tensor::<f32>()?;
        let lines = finish_lines(input, width, height, shape, lines)?;
        self.results[index] = Some(lines.clone());
        Ok(lines)
    }
}

pub struct DrawingInput {
    pub width: u32,
    pub height: u32,
    pub values: Vec<f32>,
}

impl DrawingInput {
    pub fn new(input: &RgbaImage) -> Self {
        // The generator uses downsampling by 4; round to 8 to match the browser pipeline.
        let [width, height] = [input.width(), input.height()].map(|n| n.next_multiple_of(8));
        let mut opaque = input.clone();
        for pixel in opaque.pixels_mut() {
            let a = u16::from(pixel[3]);
            for value in &mut pixel.0[..3] {
                *value = ((u16::from(*value) * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
        let resized = imageops::resize(&opaque, width, height, FilterType::Triangle);
        let size = width as usize * height as usize;
        let mut values = vec![0.0_f32; 3 * size];
        for (i, pixel) in resized.pixels().enumerate() {
            for c in 0..3 {
                values[c * size + i] = f32::from(pixel[c]) / 255.0;
            }
        }
        Self {
            width,
            height,
            values,
        }
    }
}

pub fn finish_lines(
    input: &RgbaImage,
    width: u32,
    height: u32,
    shape: &[i64],
    lines: &[f32],
) -> Fallible<RgbaImage> {
    if shape != [1, 1, i64::from(height), i64::from(width)]
        || lines.len() != (width * height) as usize
    {
        return Err(format!("Unexpected generator output shape {shape:?}").into());
    }
    let lines = RgbaImage::from_fn(width, height, |x, y| {
        let v = (lines[(y * width + x) as usize].clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgba([v, v, v, 255])
    });
    Ok(imageops::resize(
        &lines,
        input.width(),
        input.height(),
        FilterType::Triangle,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
fn model_paths(name: &str) -> impl Iterator<Item = std::path::PathBuf> {
    let local = Path::new("models").join(name);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(&local)));
    let configured = std::env::var_os("PRISMREF_MODELS").map(|dir| Path::new(&dir).join(name));
    configured
        .into_iter()
        .chain(beside)
        .chain(std::iter::once(local))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires both local Informative Drawings ONNX files"]
    fn runs_both_models_on_cpu() {
        let source = RgbaImage::from_fn(97, 61, |x, y| {
            Rgba([if x < 48 { 0 } else { 255 }, (4 * y) as u8, 110, 255])
        });
        let mut drawing = Drawing::default();
        let sketch = drawing.render(&source, Style::Sketch).unwrap();
        let contours = drawing.render(&source, Style::Contours).unwrap();
        for image in [&sketch, &contours] {
            assert_eq!(image.dimensions(), source.dimensions());
            assert!(
                image
                    .pixels()
                    .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255)
            );
            assert!(image.pixels().any(|p| p[0] < 200));
        }
        assert_ne!(sketch, contours);
    }
}
