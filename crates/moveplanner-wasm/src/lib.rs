use moveplanner_core::api;
use wasm_bindgen::prelude::*;

fn to_js_err(msg: String) -> JsValue {
    JsValue::from_str(&msg)
}

#[wasm_bindgen]
pub fn list_presets_json() -> String {
    api::presets_catalog_json()
}

#[wasm_bindgen]
pub fn parse_yaml_to_json(yaml_text: &str) -> Result<String, JsValue> {
    api::parse_yaml_to_json(yaml_text).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn scenario_json_to_yaml(scenario_json: &str) -> Result<String, JsValue> {
    api::scenario_json_to_yaml(scenario_json).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn import_inventory_csv_json(csv_text: &str) -> Result<String, JsValue> {
    api::import_inventory_csv_json(csv_text).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn solve_full_json(scenario_json: &str) -> Result<String, JsValue> {
    api::solve_full_api(scenario_json).map_err(to_js_err)
}

#[wasm_bindgen]
pub fn analyze_loan_json(payload_json: &str) -> Result<String, JsValue> {
    api::analyze_loan_api(payload_json).map_err(to_js_err)
}
