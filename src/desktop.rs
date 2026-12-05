// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(not(target_arch = "wasm32"))]
use crate::locale::choose;
#[cfg(not(target_arch = "wasm32"))]
use crate::work::Processor;
use crate::{
    drawing::Style as DrawingStyle,
    study::{PREVIEW_SIDE, Settings, StudyFrame},
};
use eframe::egui;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage, imageops::FilterType};
use std::{
    error::Error,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    io::{BufWriter, Write},
    sync::mpsc,
    thread,
};

#[cfg(target_arch = "wasm32")]
#[path = "browser_jobs.rs"]
mod browser_jobs;
#[cfg(target_arch = "wasm32")]
pub use browser_jobs::Worker;

type Fallible<T> = Result<T, Box<dyn Error>>;
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DECODE_SIDE: u32 = 16_384;
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

pub fn image_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        IMAGE_EXTENSIONS
            .iter()
            .any(|name| extension.eq_ignore_ascii_case(name))
    })
}

pub enum Import {
    Dialog,
    Clipboard,
    #[cfg(not(target_arch = "wasm32"))]
    Path(PathBuf),
    #[cfg(target_arch = "wasm32")]
    Bytes {
        name: String,
        bytes: Vec<u8>,
    },
    #[cfg(target_arch = "wasm32")]
    Dropped(egui::DroppedFileHandle),
    #[cfg(not(target_arch = "wasm32"))]
    Pasted(Arc<egui::ColorImage>),
}

#[derive(Clone)]
pub struct Source {
    pub name: String,
    pub dimensions: (u32, u32),
    pub pixels: Arc<RgbaImage>,
    #[cfg(not(target_arch = "wasm32"))]
    path: Option<PathBuf>,
}

pub enum Job {
    Open(Import),
    Clear,
    Render(Settings),
    ChooseModel(DrawingStyle),
    Export {
        frame: Arc<StudyFrame>,
        settings: Settings,
    },
}

pub enum Done {
    Opened(Source),
    Cleared,
    Rendered {
        frame: Arc<StudyFrame>,
        settings: Settings,
    },
    Exported(PathBuf),
    ModelLoaded,
    Cancelled,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Worker {
    pub jobs: mpsc::SyncSender<Job>,
    pub results: mpsc::Receiver<Result<Done, String>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    pub fn spawn(ctx: egui::Context) -> io::Result<Self> {
        let (jobs, requests) = mpsc::sync_channel(1);
        let (reply, results) = mpsc::channel();
        thread::Builder::new()
            .name("prismref-study".into())
            .spawn(move || {
                let mut source = None;
                let mut processor = Processor::default();
                while let Ok(job) = requests.recv() {
                    let result = run_job(job, &mut source, &mut processor)
                        .map_err(|error| error.to_string());
                    if reply.send(result).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })?;
        Ok(Self { jobs, results })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_job(job: Job, source: &mut Option<Source>, processor: &mut Processor) -> Fallible<Done> {
    match job {
        Job::Open(import) => {
            let Some(new_source) = open(import)? else {
                return Ok(Done::Cancelled);
            };
            let result = Done::Opened(new_source.clone());
            *source = Some(new_source);
            processor.reset_source();
            Ok(result)
        }
        Job::Clear => {
            *source = None;
            processor.reset_source();
            Ok(Done::Cleared)
        }
        Job::ChooseModel(style) => {
            let Some(path) = rfd::FileDialog::new()
                .set_title(format!(
                    "{} {}",
                    choose("Open model", "Открыть модель"),
                    style.file_name()
                ))
                .add_filter("ONNX model", &["onnx"])
                .pick_file()
            else {
                return Ok(Done::Cancelled);
            };
            processor.load_model(style, &path)?;
            Ok(Done::ModelLoaded)
        }
        Job::Render(settings) => {
            let source = source.as_ref().ok_or("Open an image first")?;
            let frame = processor.render(&source.pixels, settings)?;
            Ok(Done::Rendered {
                frame: Arc::new(frame),
                settings,
            })
        }
        Job::Export { frame, settings } => {
            let source = source.as_ref().ok_or("Open an image first")?;
            let stem = Path::new(&source.name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("study");
            let path = rfd::FileDialog::new()
                .set_title(choose("Export study as PNG", "Экспорт исследования в PNG"))
                .add_filter(choose("PNG image", "Изображение PNG"), &["png"])
                .set_file_name(format!("{stem}-{}.png", settings.mode.slug()))
                .save_file();
            let Some(path) = path else {
                return Ok(Done::Cancelled);
            };
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                return Err(choose(
                    "Choose a filename ending in .png",
                    "Укажите имя файла с расширением .png",
                )
                .into());
            }
            if source.path.as_ref().is_some_and(|original| {
                path == *original
                    || path
                        .canonicalize()
                        .is_ok_and(|candidate| candidate == *original)
            }) {
                return Err(choose(
                    "Choose an export path different from the source image",
                    "Выберите путь, отличный от исходного изображения",
                )
                .into());
            }
            export_png(&path, &frame.image)?;
            Ok(Done::Exported(path))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn open(import: Import) -> Fallible<Option<Source>> {
    match import {
        Import::Dialog => {
            let file = rfd::FileDialog::new()
                .set_title(choose("Open a reference image", "Открыть референс"))
                .add_filter(choose("Images", "Изображения"), IMAGE_EXTENSIONS)
                .pick_file();
            file.map(open_path).transpose()
        }
        Import::Path(path) => open_path(path).map(Some),
        Import::Pasted(image) => from_pasted(&image).map(Some),
        Import::Clipboard => {
            let clipboard = arboard::Clipboard::new()?.get_image()?;
            let (w, h) = (
                u32::try_from(clipboard.width)?,
                u32::try_from(clipboard.height)?,
            );
            validate_dimensions(w, h)?;
            let pixels = RgbaImage::from_raw(w, h, clipboard.bytes.into_owned())
                .ok_or("Invalid clipboard image")?;
            Ok(Some(make_source(
                choose("Clipboard image", "Изображение из буфера").into(),
                DynamicImage::ImageRgba8(pixels),
                None,
            )))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn from_pasted(image: &egui::ColorImage) -> Fallible<Source> {
    let [w, h] = image.size.map(u32::try_from);
    let (w, h) = (w?, h?);
    validate_dimensions(w, h)?;
    let bytes = image
        .pixels
        .iter()
        .flat_map(|c| c.to_srgba_unmultiplied())
        .collect();
    let pixels = RgbaImage::from_raw(w, h, bytes).ok_or("Invalid clipboard image")?;
    Ok(make_source(
        choose("Clipboard image", "Изображение из буфера").into(),
        DynamicImage::ImageRgba8(pixels),
        None,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
fn open_path(path: PathBuf) -> Fallible<Source> {
    let path = path.canonicalize()?;
    if !path.is_file() {
        return Err("Choose an image file".into());
    }
    let name = path.file_name().map_or_else(
        || "Image".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    decode(ImageReader::open(&path)?, name, Some(path))
}

fn validate_dimensions(width: u32, height: u32) -> Fallible<()> {
    let invalid = width == 0 || height == 0 || width.max(height) > MAX_DECODE_SIDE;
    // Eight bytes per pixel covers 16-bit RGBA input before conversion to RGBA8.
    if invalid || u64::from(width) * u64::from(height) * 8 > MAX_DECODE_BYTES {
        return Err("Image exceeds the decode limit (16,384 px or 32 million pixels)".into());
    }
    Ok(())
}

fn decode<R: io::BufRead + io::Seek>(
    mut reader: ImageReader<R>,
    name: String,
    path: Option<PathBuf>,
) -> Fallible<Source> {
    reader = reader.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    validate_dimensions(width, height)?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(make_source(name, image, path))
}

fn make_source(
    name: String,
    image: DynamicImage,
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] path: Option<PathBuf>,
) -> Source {
    let dimensions = (image.width(), image.height());
    let rgba = image.into_rgba8();
    let pixels = if dimensions.0.max(dimensions.1) > PREVIEW_SIDE {
        let scale = PREVIEW_SIDE as f64 / dimensions.0.max(dimensions.1) as f64;
        let sizes =
            [dimensions.0, dimensions.1].map(|side| (side as f64 * scale).round().max(1.0) as u32);
        // Apply premultiplication before filtering to prevent colored halos at alpha edges.
        let mut premultiplied = rgba;
        for p in premultiplied.pixels_mut() {
            let alpha = u16::from(p[3]);
            for channel in &mut p.0[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        let mut resized =
            image::imageops::resize(&premultiplied, sizes[0], sizes[1], FilterType::Triangle);
        for p in resized.pixels_mut() {
            let alpha = u16::from(p[3]);
            for channel in &mut p.0[..3] {
                *channel = (u16::from(*channel) * 255 + alpha / 2)
                    .checked_div(alpha)
                    .unwrap_or(0)
                    .min(255) as u8;
            }
        }
        resized
    } else {
        rgba
    };
    Source {
        name,
        dimensions,
        pixels: Arc::new(pixels),
        #[cfg(not(target_arch = "wasm32"))]
        path,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn export_png(path: &Path, image: &RgbaImage) -> Fallible<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut output = BufWriter::new(temporary.as_file_mut());
        image.write_to(&mut output, image::ImageFormat::Png)?;
        output.flush()?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_and_png_export_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preview.png");
        let rgba = RgbaImage::from_pixel(1000, 500, image::Rgba([1, 200, 3, 255]));
        export_png(&path, &rgba).unwrap();
        let source = open_path(path).unwrap();
        assert_eq!(source.dimensions, (1000, 500));
        assert_eq!(source.pixels.dimensions(), (768, 384));
        assert_eq!(source.pixels.get_pixel(0, 0).0, [1, 200, 3, 255]);
        let output = dir.path().join("study.png");
        export_png(&output, &source.pixels).unwrap();
        assert_eq!(
            &image::open(output).unwrap().into_rgba8(),
            source.pixels.as_ref()
        );
    }
}
