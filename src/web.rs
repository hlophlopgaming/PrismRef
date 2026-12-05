// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{PrismRef, desktop::Import};
use eframe::WebRunner;
use std::cell::RefCell;
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};

#[wasm_bindgen(module = "/web/browser.js")]
extern "C" {
    #[wasm_bindgen(js_name = listenForImagePaste)]
    fn listen_for_image_paste(callback: &js_sys::Function);
    #[wasm_bindgen(js_name = showStartupError)]
    fn show_startup_error(error: &JsValue);
}

thread_local! {
    static RUNNER: RefCell<Option<WebRunner>> = const { RefCell::new(None) };
}

pub fn start() {
    wasm_bindgen_futures::spawn_local(async {
        if let Err(error) = start_app().await {
            show_startup_error(&error);
        }
    });
}

async fn start_app() -> Result<(), JsValue> {
    let canvas = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("prismref"))
        .ok_or("PrismRef canvas is unavailable")?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;
    let runner = WebRunner::new();
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|cc| PrismRef::create(cc, None)),
        )
        .await?;
    RUNNER.with_borrow_mut(|current| *current = Some(runner));
    let paste = Closure::<dyn FnMut(js_sys::Uint8Array)>::new(|image: js_sys::Uint8Array| {
        RUNNER.with_borrow(|runner| {
            if let Some(mut app) = runner.as_ref().and_then(WebRunner::app_mut::<PrismRef>) {
                app.pending_import = Some(Import::Bytes {
                    name: crate::locale::choose("Clipboard image", "Изображение из буфера").into(),
                    bytes: image.to_vec(),
                });
                app.worker.request_repaint();
            }
        });
    });
    listen_for_image_paste(paste.as_ref().unchecked_ref());
    paste.forget(); // The document owns this listener for the life of the app.
    Ok(())
}
