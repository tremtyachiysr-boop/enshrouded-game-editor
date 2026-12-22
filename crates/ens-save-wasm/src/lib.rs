//! Обёртка ens-save для WebAssembly: разбор файла сохранения в JSON и сборка из JSON.

use ens_save::PureZstd;
use wasm_bindgen::prelude::*;

fn js_error(e: ens_save::SaveError) -> JsError {
    JsError::new(&e.to_string())
}

/// Байты файла -> модель в виде строки JSON.
#[wasm_bindgen]
pub fn parse(bytes: &[u8]) -> Result<String, JsError> {
    let model = ens_save::parse_with(bytes, &PureZstd).map_err(js_error)?;
    ens_save::to_json(&model).map_err(js_error)
}

/// Исходные байты файла и модель (строка JSON) -> байты нового файла. `items` — справочник предметов
/// программы (`src/data/items.json`): по нему проверяются краски, как в программе.
#[wasm_bindgen]
pub fn build(bytes: &[u8], json: &str, items: &str) -> Result<Vec<u8>, JsError> {
    let model = ens_save::from_json(json).map_err(js_error)?;
    let cat = ens_save::world::Catalog::from_items_json(items).map_err(js_error)?;
    ens_save::build_with_rules(bytes, &model, &PureZstd, cat.rules()).map_err(js_error)
}

/// Тело блока `name` без заголовка блока (распакованное); `undefined` — блока нет.
#[wasm_bindgen]
pub fn payload(bytes: &[u8], name: &str) -> Result<Option<Vec<u8>>, JsError> {
    ens_save::payload_with(bytes, name, &PureZstd).map_err(js_error)
}

/// Почему блоки с разбором остались неразобранными: JSON-массив пар `[имя, причина]`.
#[wasm_bindgen(js_name = opaqueReasons)]
pub fn opaque_reasons(bytes: &[u8]) -> Result<String, JsError> {
    let list = ens_save::opaque_reasons(bytes, &PureZstd).map_err(js_error)?;
    serde_json::to_string(&list).map_err(|e| JsError::new(&e.to_string()))
}

/// Мир для предпросмотра: имя и сундуки (`ens_save::world::world_view`) в виде строки JSON.
/// `items` — справочник предметов программы (`src/data/items.json`).
#[wasm_bindgen(js_name = worldView)]
pub fn world_view(bytes: &[u8], items: &str) -> Result<String, JsError> {
    let cat = ens_save::world::Catalog::from_items_json(items).map_err(js_error)?;
    let view = ens_save::world::world_view(bytes, &cat, &PureZstd).map_err(js_error)?;
    serde_json::to_string(&view).map_err(|e| JsError::new(&e.to_string()))
}

/// Правки мира (JSON-массив `WorldEdit`) -> байты нового файла; те же проверки, что у команды `world_write`.
#[wasm_bindgen(js_name = worldApply)]
pub fn world_apply(bytes: &[u8], edits: &str, items: &str) -> Result<Vec<u8>, JsError> {
    let cat = ens_save::world::Catalog::from_items_json(items).map_err(js_error)?;
    let edits: Vec<ens_save::world::WorldEdit> = serde_json::from_str(edits).map_err(|e| JsError::new(&e.to_string()))?;
    ens_save::world::apply_edits(bytes, &edits, &cat, &PureZstd).map_err(js_error)
}
