// SPDX-License-Identifier: GPL-3.0-or-later
#[cfg(not(target_arch = "wasm32"))]
use crate::drawing::{Drawing, Style};
use crate::{
    paint, simplify,
    study::{self, Mode, Prepared, Settings, StudyFrame},
};
use image::RgbaImage;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::sync::Arc;

/// A local model or frame could not be prepared.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Error(String);

struct Recipes {
    target: [u8; 3],
    mask: u32,
    result: Arc<[paint::Recipe]>,
}

/// Keeps one working preview, two model sessions and the last analysis of one reference.
#[derive(Default)]
pub struct Processor {
    prepared: Option<Prepared>,
    #[cfg(not(target_arch = "wasm32"))]
    drawing: Drawing,
    palette: Option<(u8, Arc<[study::Tone]>)>,
    recipes: Option<Recipes>,
}

impl Processor {
    /// Clears source-dependent buffers while keeping the user's loaded generators.
    pub fn reset_source(&mut self) {
        self.prepared = None;
        #[cfg(not(target_arch = "wasm32"))]
        self.drawing.reset_source();
        self.palette = None;
        self.recipes = None;
    }

    /// Replaces one line-art generator with a local ONNX file.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_model(&mut self, style: Style, path: &Path) -> Result<(), Error> {
        self.drawing
            .load(style, path)
            .map_err(|error| Error(error.to_string()))
    }

    /// Builds a study frame at the supplied preview dimensions.
    pub fn render(&mut self, source: &RgbaImage, settings: Settings) -> Result<StudyFrame, Error> {
        let size = source.width().max(source.height());
        if source.is_empty() || size > study::PREVIEW_SIDE {
            return Err(Error("Invalid Color Study preview dimensions".into()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if settings.mode == Mode::Drawing {
            let mut image = self
                .drawing
                .render(source, settings.drawing_style)
                .map_err(|error| Error(error.to_string()))?;
            settings.grid.draw(&mut image);
            return Ok(StudyFrame::plain(image));
        }
        let mut frame = study::render(source, settings, &mut self.prepared);
        if settings.mode == Mode::Original {
            if settings.extract_colors {
                let (count, result) = self.palette.get_or_insert_with(|| (0, Arc::default()));
                if *count != settings.color_count {
                    if self
                        .prepared
                        .as_ref()
                        .is_none_or(|prepared| prepared.radius != 0)
                    {
                        self.prepared = Some(Prepared::new(source, 0));
                    }
                    if let Some(prepared) = &self.prepared {
                        *result =
                            simplify::palette(source, &prepared.lab, settings.color_count).into();
                    }
                    *count = settings.color_count;
                }
                frame.palette = Arc::clone(result);
            }
            if let Some(target) = settings.picked {
                let mask = settings.own_paints;
                if self
                    .recipes
                    .as_ref()
                    .is_none_or(|r| r.target != target || r.mask != mask)
                {
                    self.recipes = Some(Recipes {
                        target,
                        mask,
                        result: paint::recipes(target, mask).into(),
                    });
                }
                if let Some(recipes) = &self.recipes {
                    frame.recipes = Arc::clone(&recipes.result);
                }
            }
        }
        Ok(frame)
    }
}
