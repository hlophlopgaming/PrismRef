// SPDX-License-Identifier: GPL-3.0-or-later
use super::{Done, Import, Job, Source, decode};
use crate::{
    drawing::{DrawingInput, Style, finish_lines},
    locale::choose,
    study::{Mode, Settings, StudyFrame},
    work::Processor,
};
use eframe::egui;
use image::{ImageFormat, ImageReader, RgbaImage};
use js_sys::{Array, Float32Array, Promise, Uint8Array};
use std::{
    cell::Cell,
    io,
    io::Cursor,
    path::Path,
    rc::Rc,
    sync::{Arc, mpsc},
};
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};
use wasm_bindgen_futures::{JsFuture, spawn_local};

#[wasm_bindgen(module = "/web/browser.js")]
extern "C" {
    #[wasm_bindgen(js_name = chooseFile)]
    fn choose_file(accept: &str) -> Promise;
    #[wasm_bindgen(js_name = readClipboardImage)]
    fn read_clipboard_image() -> Promise;
    #[wasm_bindgen(js_name = afterPaint)]
    fn after_paint() -> Promise;
    #[wasm_bindgen(js_name = loadDrawingModel)]
    fn load_drawing_model(style: &str, data: Uint8Array) -> Promise;
    #[wasm_bindgen(js_name = renderDrawing)]
    fn render_drawing(style: &str, input: Float32Array, width: u32, height: u32) -> Promise;
    #[wasm_bindgen(catch, js_name = downloadPng)]
    fn download_png(filename: &str, bytes: Uint8Array) -> Result<(), JsValue>;
}

pub struct Worker {
    ctx: egui::Context,
    pub jobs: Jobs,
    pub results: mpsc::Receiver<Result<Done, String>>,
}

pub struct Jobs {
    ctx: egui::Context,
    state: Rc<Cell<Option<State>>>,
    reply: mpsc::Sender<Result<Done, String>>,
}

#[derive(Default)]
struct State {
    source: Option<Source>,
    processor: Processor,
    drawings: [Option<RgbaImage>; 2],
}

impl Worker {
    pub fn spawn(ctx: egui::Context) -> io::Result<Self> {
        let (reply, results) = mpsc::channel();
        let jobs = Jobs {
            ctx: ctx.clone(),
            state: Rc::new(Cell::new(Some(State::default()))),
            reply,
        };
        Ok(Self { ctx, jobs, results })
    }

    pub fn request_repaint(&self) {
        self.ctx.request_repaint();
    }
}

impl Jobs {
    pub fn try_send(&self, job: Job) -> Result<(), mpsc::TrySendError<Job>> {
        let Some(mut state) = self.state.take() else {
            return Err(mpsc::TrySendError::Full(job));
        };
        let (slot, reply, ctx) = (self.state.clone(), self.reply.clone(), self.ctx.clone());
        spawn_local(async move {
            let result = state.run(job).await;
            slot.set(Some(state));
            if reply.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
        Ok(())
    }
}

impl State {
    async fn run(&mut self, job: Job) -> Result<Done, String> {
        match job {
            Job::Open(import) => {
                let Some(source) = open(import).await? else {
                    return Ok(Done::Cancelled);
                };
                self.processor.reset_source();
                self.drawings = [None, None];
                self.source = Some(source.clone());
                Ok(Done::Opened(source))
            }
            Job::Clear => {
                *self = Self::default();
                Ok(Done::Cleared)
            }
            Job::Render(settings) => {
                let source = self.source.as_ref().ok_or("Open an image first")?;
                let _ = JsFuture::from(after_paint()).await;
                let frame = if settings.mode == Mode::Drawing {
                    let mut image =
                        drawing(&mut self.drawings, &source.pixels, settings.drawing_style).await?;
                    settings.grid.draw(&mut image);
                    StudyFrame::plain(image)
                } else {
                    self.processor
                        .render(&source.pixels, settings)
                        .map_err(|error| error.to_string())?
                };
                Ok(Done::Rendered {
                    frame: Arc::new(frame),
                    settings,
                })
            }
            Job::ChooseModel(style) => {
                let Some((_, bytes)) = read_file(".onnx").await? else {
                    return Ok(Done::Cancelled);
                };
                if bytes.length() > 64 * 1024 * 1024 {
                    return Err(choose(
                        "Choose an ONNX model under 64 MiB.",
                        "Выберите модель ONNX размером до 64 МиБ.",
                    )
                    .into());
                }
                JsFuture::from(load_drawing_model(style.file_name(), bytes))
                    .await
                    .map_err(js_error)?;
                self.drawings[style as usize] = None;
                Ok(Done::ModelLoaded)
            }
            Job::Export { frame, settings } => {
                let source = self.source.as_ref().ok_or("Open an image first")?;
                export(source, &frame, settings)
            }
        }
    }
}

async fn open(import: Import) -> Result<Option<Source>, String> {
    let (name, bytes) = match import {
        Import::Dialog => {
            let Some((name, bytes)) = read_file(".png,.jpg,.jpeg,.webp,.gif,.bmp").await? else {
                return Ok(None);
            };
            (name, bytes.to_vec())
        }
        Import::Clipboard => {
            let image = JsFuture::from(read_clipboard_image())
                .await
                .map_err(js_error)?;
            (
                choose("Clipboard image", "Изображение из буфера").into(),
                Uint8Array::from(image).to_vec(),
            )
        }
        Import::Bytes { name, bytes } => (name, bytes),
        Import::Dropped(file) => (
            file.path().to_string_lossy().into_owned(),
            file.bytes_async().await?,
        ),
    };
    decode(ImageReader::new(Cursor::new(bytes)), name, None)
        .map(Some)
        .map_err(|error| error.to_string())
}

async fn read_file(accept: &str) -> Result<Option<(String, Uint8Array)>, String> {
    let value = JsFuture::from(choose_file(accept))
        .await
        .map_err(js_error)?;
    if value.is_null() {
        return Ok(None);
    }
    let file = Array::from(&value);
    Ok(Some((
        file.get(0).as_string().ok_or("Missing filename")?,
        Uint8Array::from(file.get(1)),
    )))
}

async fn drawing(
    cache: &mut [Option<RgbaImage>; 2],
    source: &RgbaImage,
    style: Style,
) -> Result<RgbaImage, String> {
    let entry = &mut cache[style as usize];
    if let Some(image) = entry {
        return Ok(image.clone());
    }
    let DrawingInput {
        width,
        height,
        values,
    } = DrawingInput::new(source);
    let output = JsFuture::from(render_drawing(
        style.file_name(),
        Float32Array::from(values.as_slice()),
        width,
        height,
    ))
    .await
    .map_err(js_error)?;
    let pair = Array::from(&output);
    let shape: Vec<i64> = Array::from(&pair.get(0))
        .iter()
        .filter_map(|value| value.as_f64())
        .map(|value| value as i64)
        .collect();
    let lines = Float32Array::from(pair.get(1)).to_vec();
    let image =
        finish_lines(source, width, height, &shape, &lines).map_err(|error| error.to_string())?;
    *entry = Some(image.clone());
    Ok(image)
}

fn export(source: &Source, frame: &StudyFrame, settings: Settings) -> Result<Done, String> {
    let stem = Path::new(&source.name)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("study");
    let filename = format!("{stem}-{}.png", settings.mode.slug());
    let mut buffer = Cursor::new(Vec::new());
    frame
        .image
        .write_to(&mut buffer, ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    download_png(&filename, Uint8Array::from(buffer.get_ref().as_slice())).map_err(js_error)?;
    Ok(Done::Exported(filename.into()))
}

fn js_error(error: JsValue) -> String {
    if let Some(error) = error.dyn_ref::<js_sys::Error>() {
        error.message().into()
    } else {
        error.as_string().unwrap_or_else(|| {
            choose(
                "The browser could not complete the request.",
                "Браузер не смог выполнить запрос.",
            )
            .into()
        })
    }
}
