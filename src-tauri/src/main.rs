#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod server;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use adt_tauri_host::{
    acquire_single_instance, attach_parent_console_if_needed, bind_loopback_port, HostCliOptions,
};
use moveplanner_core::model::BoundMode;
use moveplanner_core::{
    build_html_report, build_markdown_report, pick_winner, run_sensitivity, solve,
    CROSS_COUNTRY_YAML, MoveScenario,
};

#[tauri::command]
fn engine_dispatch(op: String, payload: String) -> Result<String, String> {
    server::dispatch_op(&op, &payload)
}

#[tauri::command]
fn export_report(kind: String, scenario_json: String) -> Result<String, String> {
    let scen: MoveScenario =
        serde_json::from_str(&scenario_json).map_err(|e| format!("Invalid scenario: {e}"))?;
    scen.validate().map_err(|e| e.to_string())?;
    let out = solve(&scen, BoundMode::Expected, false);
    let win = pick_winner(&scen, &out);
    let sens = run_sensitivity(&scen);
    let base_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    match kind.as_str() {
        "md" => {
            let path = base_dir.join("moveplanner_report.md");
            let content = build_markdown_report(&scen.name, &out, &win, &sens);
            std::fs::write(&path, content).map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        }
        "html" => {
            let path = base_dir.join("moveplanner_report.html");
            let content = build_html_report(&scen.name, &out, &win, &sens);
            std::fs::write(&path, content).map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        }
        other => Err(format!("Unsupported export kind: {other}")),
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

fn take_screenshot(out_path: &Path) -> i32 {
    let Ok(listener) = bind_loopback_port(None) else {
        eprintln!("Failed to bind screenshot loopback server");
        return 1;
    };
    let Ok(addr) = listener.local_addr() else {
        return 1;
    };
    thread_spawn(listener);

    let url = format!("http://{addr}/");
    let mut browsers = vec![PathBuf::from("msedge.exe"), PathBuf::from("chrome.exe")];
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        browsers.push(
            PathBuf::from(pf86)
                .join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe"),
        );
    }
    for browser in browsers {
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let res = Command::new(&browser)
            .args([
                "--headless=new",
                "--disable-gpu",
                "--window-size=1280,800",
                &format!("--screenshot={}", out_path.display()),
                &url,
            ])
            .status();
        if res.is_ok_and(|s| s.success()) && out_path.is_file() {
            println!("Screenshot captured: {}", out_path.display());
            return 0;
        }
    }
    eprintln!("Could not find headless Edge/Chrome for --screenshot");
    1
}

fn thread_spawn(listener: std::net::TcpListener) {
    std::thread::spawn(move || server::run_accept_loop(listener));
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    if raw_args.iter().any(|a| a == "--self-test") {
        attach_parent_console_if_needed(&HostCliOptions {
            self_test: true,
            ..Default::default()
        });
        let scen = MoveScenario::from_yaml(CROSS_COUNTRY_YAML).expect("preset scenario");
        let out = solve(&scen, BoundMode::Expected, false);
        let win = pick_winner(&scen, &out);
        println!(
            "SELF_TEST_OK moveplanner {} feasible={} winner=${:.2}",
            env!("CARGO_PKG_VERSION"),
            out.n_feasible,
            win.winner.map_or(0.0, |w| w.total_usd)
        );
        let _ = std::io::stdout().flush();
        return;
    }

    if let Some(pos) = raw_args
        .iter()
        .position(|a| a == "--headless" || a == "--headless-server")
    {
        attach_parent_console_if_needed(&HostCliOptions {
            headless: true,
            ..Default::default()
        });
        let port = raw_args.get(pos + 1).and_then(|s| s.parse::<u16>().ok());
        if let Err(err) = server::serve_headless(port) {
            eprintln!("Headless server error: {err}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(pos) = raw_args
        .iter()
        .position(|a| a == "--screenshot" || a.starts_with("--screenshot="))
    {
        attach_parent_console_if_needed(&HostCliOptions {
            screenshot: Some(PathBuf::from("out.png")),
            ..Default::default()
        });
        let target = raw_args[pos]
            .strip_prefix("--screenshot=")
            .map(PathBuf::from)
            .or_else(|| raw_args.get(pos + 1).map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("assets/screenshots/01_dashboard_dark.png"));
        std::process::exit(take_screenshot(&target));
    }

    let _guard = match acquire_single_instance("moveplanner") {
        Ok(g) => g,
        Err(_) => return,
    };

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            engine_dispatch,
            export_report,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running MovePlanner application");
}
