use protodactyl_model::ProtodactylError;
use wasm_bindgen::Clamped;
use wasm_bindgen::prelude::*;

use crate::engine::{Engine, error_value, internal_error_value};
use crate::stage::Cast;

pub fn encode_json(text: &str) -> JsValue {
    match js_sys::JSON::parse(text) {
        Ok(value) => value,
        Err(_) => {
            let fallback = internal_error_value("cannot encode result for JavaScript");
            js_sys::JSON::parse(&fallback.to_string()).unwrap_or_else(|_| {
                let object = js_sys::Object::new();
                let set = |key: &str, value: JsValue| {
                    let _ = js_sys::Reflect::set(&object, &JsValue::from_str(key), &value);
                };
                set("code", JsValue::from_str("INTERNAL"));
                set("message", JsValue::from_str("cannot encode result"));
                set("hint", JsValue::NULL);
                object.into()
            })
        }
    }
}

fn to_js(value: &serde_json::Value) -> JsValue {
    encode_json(&value.to_string())
}

fn js_error(error: ProtodactylError) -> JsValue {
    to_js(&error_value(&error))
}

#[wasm_bindgen]
pub struct RenderResult {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

#[wasm_bindgen]
impl RenderResult {
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }

    #[wasm_bindgen(getter)]
    pub fn rgba(&self) -> Clamped<Vec<u8>> {
        Clamped(self.rgba.clone())
    }
}

#[wasm_bindgen]
pub struct Session {
    engine: Engine,
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn new(files_json: &str) -> Result<Session, JsValue> {
        Engine::new(files_json)
            .map(|engine| Session { engine })
            .map_err(js_error)
    }

    pub fn add_asset(&mut self, path: &str, bytes: &[u8]) {
        self.engine.add_asset(path, bytes);
    }

    pub fn remove_asset(&mut self, path: &str) {
        self.engine.remove_asset(path);
    }

    pub fn update(&mut self, files_json: &str) -> Result<(), JsValue> {
        self.engine.update(files_json).map_err(js_error)
    }

    pub fn update_files(&mut self, files_json: &str) -> Result<(), JsValue> {
        self.engine.update_files(files_json).map_err(js_error)
    }

    pub fn apply(&mut self, ops_json: &str) -> Result<JsValue, JsValue> {
        self.engine
            .apply(ops_json)
            .map(|value| to_js(&value))
            .map_err(js_error)
    }

    pub fn layout(
        &mut self,
        screen: &str,
        state: Option<String>,
        mode: Option<String>,
        device: Option<String>,
    ) -> Result<JsValue, JsValue> {
        self.engine
            .framed_layout(screen, state.as_deref(), mode.as_deref(), device.as_deref())
            .map(|value| to_js(&value))
            .map_err(js_error)
    }

    pub fn render(
        &mut self,
        screen: &str,
        state: Option<String>,
        mode: Option<String>,
        device: Option<String>,
        scale: f64,
        frame: bool,
    ) -> Result<RenderResult, JsValue> {
        self.engine
            .render(
                screen,
                state.as_deref(),
                mode.as_deref(),
                device.as_deref(),
                scale,
                frame,
            )
            .map(|image| RenderResult {
                width: image.width,
                height: image.height,
                rgba: image.rgba,
            })
            .map_err(js_error)
    }

    pub fn play(&mut self, cast_json: &str, now: f64) -> Result<(), JsValue> {
        let cast: Cast = serde_json::from_str(cast_json).map_err(|error| {
            to_js(&internal_error_value(&format!(
                "cannot read the preview request: {error}"
            )))
        })?;
        self.engine.play(&cast, now).map_err(js_error)
    }

    pub fn play_frame(&mut self, now: f64) -> JsValue {
        let frame = self.engine.stage.frame(now);
        to_js(&serde_json::to_value(frame).unwrap_or_default())
    }

    pub fn play_raster(&self, id: u32) -> Option<RenderResult> {
        let raster = self.engine.stage.raster(id)?;
        Some(RenderResult {
            width: raster.pixels.width(),
            height: raster.pixels.height(),
            rgba: raster.straight_rgba(),
        })
    }

    pub fn play_rects(&self, screen: &str, ids: Vec<String>) -> JsValue {
        let rects = self.engine.stage.hit_rects(screen, &ids);
        to_js(&serde_json::to_value(rects).unwrap_or_default())
    }

    pub fn play_press(&mut self, screen: &str, id: &str, x: f64, y: f64, now: f64) {
        if let Some(player) = self.engine.stage.player() {
            player.press(screen, id, (x, y), now);
        }
    }

    pub fn play_release(&mut self, now: f64) {
        if let Some(player) = self.engine.stage.player() {
            player.release(now);
        }
    }

    pub fn play_grab(&mut self, x: f64, y: f64, dx: f64, dy: f64) -> bool {
        self.engine
            .stage
            .player()
            .is_some_and(|player| player.grab((x, y), (dx, dy)))
    }

    pub fn play_drag(&mut self, dx: f64, dy: f64, now: f64) {
        if let Some(player) = self.engine.stage.player() {
            player.drag((dx, dy), now);
        }
    }

    pub fn play_let_go(&mut self, vx: f64, vy: f64, now: f64) {
        if let Some(player) = self.engine.stage.player() {
            player.let_go((vx, vy), now);
        }
    }

    pub fn play_wheel(&mut self, x: f64, y: f64, dx: f64, dy: f64, now: f64) -> bool {
        self.engine
            .stage
            .player()
            .is_some_and(|player| player.wheel((x, y), (dx, dy), now))
    }

    pub fn play_close(&mut self) {
        self.engine.stage.close();
    }

    pub fn component_layout(
        &mut self,
        id: &str,
        mode: Option<String>,
        all: bool,
    ) -> Result<JsValue, JsValue> {
        self.engine
            .component_layout(id, mode.as_deref(), all)
            .map(|value| to_js(&value))
            .map_err(js_error)
    }

    pub fn render_component(
        &mut self,
        id: &str,
        mode: Option<String>,
        scale: f64,
        all: bool,
    ) -> Result<RenderResult, JsValue> {
        self.engine
            .render_component(id, mode.as_deref(), scale, all)
            .map(|image| RenderResult {
                width: image.width,
                height: image.height,
                rgba: image.rgba,
            })
            .map_err(js_error)
    }

    pub fn warnings(&self) -> Vec<String> {
        self.engine.warnings()
    }

    pub fn missing_assets(&self) -> Vec<String> {
        self.engine.missing_assets()
    }

    pub fn missing_assets_in(&self, screens: Vec<String>) -> Vec<String> {
        self.engine.missing_assets_in(&screens)
    }
}
