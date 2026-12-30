//! Entrada de la página. `web/index.html` descarga los datos y los íconos junto con este módulo y los entrega aquí:
//! desde ese momento la app no vuelve a usar la red.

use wasm_bindgen::prelude::*;

use crate::app::App;
use crate::data::Sources;

#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement, data: String, icons: Vec<u8>) -> Result<(), JsValue> {
    let sources: Sources = serde_json::from_str(&data).map_err(|e| JsValue::from_str(&format!("datos: {e}")))?;
    let create = move |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, _> {
        Ok(Box::new(App::offline(&cc.egui_ctx, sources, &icons)?))
    };
    eframe::WebRunner::new().start(canvas, eframe::WebOptions::default(), Box::new(create)).await
}
