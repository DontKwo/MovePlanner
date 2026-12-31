use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use chrono::{NaiveDate, Utc};
use moveplanner_core::model::BoundMode;
use moveplanner_core::research::ResearchCase;
use moveplanner_core::{
    build_html_report, build_markdown_report, calc_monthly_payment, pick_winner, run_sensitivity,
    solve, MoveScenario, CROSS_COUNTRY_YAML,
};

fn print_help() {
    println!("MovePlanner CLI");
    println!("  --self-test    Run built-in synthetic validation");
    println!("  compare <research.json> [--as-of YYYY-MM-DD]   Rank sourced moving quotes");
    println!("  solve          Evaluate scenario YAML file");
    println!("  loan           Compute vehicle purchase loan payments");
    println!("  --help         Show this message");
}

fn self_test() -> ExitCode {
    let Ok(scen) = MoveScenario::from_yaml(CROSS_COUNTRY_YAML) else {
        eprintln!("Failed to load built-in preset");
        return ExitCode::FAILURE;
    };
    let out = solve(&scen, BoundMode::Expected, false);
    let win = pick_winner(&scen, &out);
    if win.winner.is_none() || out.plans.is_empty() {
        eprintln!("Self-test produced no feasible plans");
        return ExitCode::FAILURE;
    }
    let sens = run_sensitivity(&scen);
    println!(
        "MovePlanner CLI self-test passed: {} feasible plans, {} sensitivity cases",
        out.n_feasible,
        sens.len()
    );
    ExitCode::SUCCESS
}

fn run_solve(args: &[String]) -> ExitCode {
    let Some(path) = args.first() else {
        eprintln!("Missing <scenario.yaml>");
        return ExitCode::FAILURE;
    };
    let Ok(yaml_text) = fs::read_to_string(path) else {
        eprintln!("Could not read scenario file: {path}");
        return ExitCode::FAILURE;
    };
    let scen = match MoveScenario::from_yaml(&yaml_text) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let mut bound = BoundMode::Expected;
    let mut md_out: Option<PathBuf> = None;
    let mut html_out: Option<PathBuf> = None;
    let mut json_out: Option<PathBuf> = None;
    let mut idx = 1;
    while idx < args.len() {
        match args[idx].as_str() {
            "--bound" if idx + 1 < args.len() => {
                match BoundMode::from_str_opt(&args[idx + 1]) {
                    Ok(b) => bound = b,
                    Err(e) => {
                        eprintln!("{e}");
                        return ExitCode::FAILURE;
                    }
                }
                idx += 2;
            }
            "--md" if idx + 1 < args.len() => {
                md_out = Some(PathBuf::from(&args[idx + 1]));
                idx += 2;
            }
            "--html" if idx + 1 < args.len() => {
                html_out = Some(PathBuf::from(&args[idx + 1]));
                idx += 2;
            }
            "--json" if idx + 1 < args.len() => {
                json_out = Some(PathBuf::from(&args[idx + 1]));
                idx += 2;
            }
            other => {
                eprintln!("Unknown option: {other}");
                return ExitCode::FAILURE;
            }
        }
    }

    let out = solve(&scen, bound, false);
    let win = pick_winner(&scen, &out);
    let sens = run_sensitivity(&scen);
    if let Some(p) = md_out {
        let md = build_markdown_report(&scen.name, &out, &win, &sens);
        if fs::write(&p, md).is_err() {
            eprintln!("Failed writing markdown report");
            return ExitCode::FAILURE;
        }
    }
    if let Some(p) = html_out {
        let html = build_html_report(&scen.name, &out, &win, &sens);
        if fs::write(&p, html).is_err() {
            eprintln!("Failed writing html report");
            return ExitCode::FAILURE;
        }
    }
    if let Some(p) = json_out {
        let payload = serde_json::json!({
            "solve": out,
            "winner": win,
            "sensitivity": sens,
        });
        if fs::write(
            &p,
            serde_json::to_string_pretty(&payload).unwrap_or_default(),
        )
        .is_err()
        {
            eprintln!("Failed writing json report");
            return ExitCode::FAILURE;
        }
    }
    if let Some(w) = &win.winner {
        println!(
            "Winner: {} | Total: ${:.2} | {} days | {:.1} drive h",
            w.label, w.total_usd, w.days, w.drive_h
        );
    } else {
        println!("No feasible plans found ({} evaluated)", out.n_eval);
    }
    ExitCode::SUCCESS
}

fn compare(args: &[String]) -> Result<String, String> {
    let (path, as_of) = match args {
        [path] => (path, Utc::now().date_naive()),
        [path, option, value] if option == "--as-of" => (
            path,
            value
                .parse::<NaiveDate>()
                .map_err(|_| "Invalid --as-of date (expected YYYY-MM-DD)")?,
        ),
        _ => return Err("Usage: compare <research.json> [--as-of YYYY-MM-DD]".into()),
    };
    let input =
        fs::read_to_string(path).map_err(|err| format!("Cannot read research file: {err}"))?;
    let case: ResearchCase =
        serde_json::from_str(&input).map_err(|err| format!("Invalid research: {err}"))?;
    serde_json::to_string_pretty(&case.compare(as_of)?).map_err(|err| err.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_help();
        return ExitCode::SUCCESS;
    }
    match args[0].as_str() {
        "--self-test" => self_test(),
        "compare" => match compare(&args[1..]) {
            Ok(report) => {
                println!("{report}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        "solve" => run_solve(&args[1..]),
        "loan" if args.len() == 6 => {
            let price: f64 = args[1].parse().unwrap_or(0.0);
            let tax: f64 = args[2].parse().unwrap_or(0.0);
            let down: f64 = args[3].parse().unwrap_or(0.0);
            let apr: f64 = args[4].parse().unwrap_or(0.0);
            let months: u32 = args[5].parse().unwrap_or(60);
            let otd = price * (1.0 + tax);
            let financed = (otd - down).max(0.0);
            let pmt = calc_monthly_payment(financed, apr, months);
            println!("OTD=${otd:.2} Financed=${financed:.2} Monthly=${pmt:.2}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Unknown command: {other}");
            print_help();
            ExitCode::FAILURE
        }
    }
}
