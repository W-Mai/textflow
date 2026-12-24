#[cfg(any(target_arch = "wasm32", test))]
mod archive;
mod font;
mod scaffold;
mod scenes;

pub use scaffold::{catalog, files};
pub use scenes::SCENES;
pub use scenes::{analyze, Options, Response};

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::{analyze, archive, catalog, files, Options, SCENES};
    use serde::Serialize;
    use wasm_bindgen::prelude::*;

    fn object<T: Serialize>(value: &T) -> JsValue {
        let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
        value.serialize(&serializer).unwrap_or(JsValue::NULL)
    }

    #[wasm_bindgen]
    pub fn analyze_scene(scene: &str, text: &str, options: JsValue) -> JsValue {
        let options = serde_wasm_bindgen::from_value::<Options>(options);
        match options {
            Ok(options) => object(&analyze(scene, text, &options)),
            Err(error) => object(&serde_json::json!({
                "scene": scene,
                "ok": false,
                "error": { "kind": "InvalidOptions", "message": error.to_string() }
            })),
        }
    }

    #[wasm_bindgen]
    pub fn feature_catalog() -> JsValue {
        object(&catalog())
    }

    #[wasm_bindgen]
    pub fn scene_catalog() -> JsValue {
        object(&SCENES)
    }

    #[wasm_bindgen]
    pub fn scaffold_files(selected: Vec<String>) -> JsValue {
        match files(&selected) {
            Ok(files) => object(&serde_json::json!({ "ok": true, "files": files })),
            Err(error) => object(&serde_json::json!({ "ok": false, "error": error })),
        }
    }

    #[wasm_bindgen]
    pub fn zip_files(files: JsValue) -> Result<Vec<u8>, JsValue> {
        let files: Vec<archive::ArchiveFile> = serde_wasm_bindgen::from_value(files)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        archive::zip(&files).map_err(|error| JsValue::from_str(&error))
    }
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
