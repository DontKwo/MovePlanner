use std::{fs, path::PathBuf, process::Command};

use serde_json::{json, Value};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/sample_case/research.json")
}

fn compare(input: &std::path::Path, date: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_moveplanner-cli"))
        .args(["compare", input.to_str().unwrap(), "--as-of", date])
        .output()
        .unwrap()
}

#[test]
fn ranks_only_complete_verified_quotes_and_preserves_search_gaps() -> () {
    let output = compare(&fixture(), "2099-05-12");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["coverage"][2]["status"], "blocked");
    assert_eq!(report["ranked"][0]["provider"]["id"], "sample-container");
    assert_eq!(report["ranked"][0]["total_cents"], 280000);
    assert_eq!(report["ranked"].as_array().unwrap().len(), 1);
    assert!(report["pending"].as_array().unwrap().iter().any(|item| {
        item["provider"]["id"] == "sample-local"
            && item["reasons"]
                .as_array()
                .unwrap()
                .contains(&json!("Missing fees"))
    }));
}

#[test]
fn expired_quotes_are_not_ranked() -> () {
    let output = compare(&fixture(), "2099-05-26");
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ranked"], json!([]));
    assert!(report["pending"][0]["reasons"]
        .as_array()
        .unwrap()
        .contains(&json!("Quote expired")));
}

#[test]
fn future_search_coverage_cannot_be_used() -> () {
    let output = compare(&fixture(), "2099-05-09");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("future check date"));
}

#[test]
fn invalid_date_returns_failure_without_a_report() -> () {
    let output = compare(&fixture(), "2099-02-30");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--as-of"));
}

#[test]
fn synthetic_fixture_is_valid_json() -> () {
    assert!(serde_json::from_str::<Value>(&fs::read_to_string(fixture()).unwrap()).is_ok());
}
