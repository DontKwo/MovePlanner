pub mod cargo;
pub mod loan;
pub mod model;
pub mod report;
#[cfg(not(target_arch = "wasm32"))]
pub mod research;
pub mod routing;
pub mod solver;

use serde::{Deserialize, Serialize};

pub use loan::{calc_monthly_payment, LoanAnalysisRequest, LoanAnalysisResult, PurchaseQuote};
pub use model::{BoundMode, MoveScenario};
pub use report::{build_html_report, build_markdown_report, render_tornado_svg};
pub use solver::{
    pick_winner, run_sensitivity, solve, PlanResult, RejectionEntry, SensitivityRow, SolveOutput,
    WinnerSelection,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub yaml: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullAnalysisResponse {
    pub scenario: MoveScenario,
    pub solve: SolveOutput,
    pub winner: WinnerSelection,
    pub sensitivity: Vec<SensitivityRow>,
    pub markdown_report: String,
    pub tornado_svg_dark: String,
    pub tornado_svg_light: String,
}

pub const CROSS_COUNTRY_YAML: &str = include_str!("../../../scenarios/sample_cross_country.yaml");
pub const REGIONAL_RELOCATION_YAML: &str =
    include_str!("../../../scenarios/sample_regional_relocation.yaml");

pub mod api {
    use super::*;

    pub fn presets_catalog() -> Vec<PresetSummary> {
        let mut out = Vec::new();
        for (id, yaml) in [
            ("sample_cross_country", CROSS_COUNTRY_YAML),
            ("sample_regional_relocation", REGIONAL_RELOCATION_YAML),
        ] {
            if let Ok(scen) = MoveScenario::from_yaml(yaml) {
                out.push(PresetSummary {
                    id: id.into(),
                    name: scen.name,
                    description: scen.description,
                    yaml: yaml.into(),
                });
            }
        }
        out
    }

    pub fn presets_catalog_json() -> String {
        serde_json::to_string(&presets_catalog()).unwrap_or_else(|_| "[]".into())
    }

    pub fn parse_yaml_to_json(yaml_text: &str) -> Result<String, String> {
        let scen = MoveScenario::from_yaml(yaml_text).map_err(|e| e.to_string())?;
        serde_json::to_string(&scen).map_err(|e| e.to_string())
    }

    pub fn scenario_json_to_yaml(scenario_json: &str) -> Result<String, String> {
        let scen: MoveScenario = serde_json::from_str(scenario_json).map_err(|e| e.to_string())?;
        scen.validate().map_err(|e| e.to_string())?;
        scen.to_yaml().map_err(|e| e.to_string())
    }

    pub fn import_inventory_csv_json(csv_text: &str) -> Result<String, String> {
        let items = MoveScenario::parse_inventory_csv(csv_text).map_err(|e| e.to_string())?;
        serde_json::to_string(&items).map_err(|e| e.to_string())
    }

    pub fn solve_full_api(scenario_json: &str) -> Result<String, String> {
        let scen: MoveScenario = serde_json::from_str(scenario_json).map_err(|e| e.to_string())?;
        scen.validate().map_err(|e| e.to_string())?;
        let solve_out = solve(&scen, BoundMode::Expected, false);
        let winner = pick_winner(&scen, &solve_out);
        let sensitivity = run_sensitivity(&scen);
        let markdown_report = build_markdown_report(&scen.name, &solve_out, &winner, &sensitivity);
        let tornado_svg_dark = render_tornado_svg(&sensitivity, false);
        let tornado_svg_light = render_tornado_svg(&sensitivity, true);
        let resp = FullAnalysisResponse {
            scenario: scen,
            solve: solve_out,
            winner,
            sensitivity,
            markdown_report,
            tornado_svg_dark,
            tornado_svg_light,
        };
        serde_json::to_string(&resp).map_err(|e| e.to_string())
    }

    pub fn analyze_loan_api(payload_json: &str) -> Result<String, String> {
        let req: LoanAnalysisRequest = serde_json::from_str(payload_json).map_err(|e| e.to_string())?;
        let res = req
            .quote
            .analyze(req.down_payment_usd, req.apr, req.months);
        serde_json::to_string(&res).map_err(|e| e.to_string())
    }
}
