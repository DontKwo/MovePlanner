use std::time::Instant;

use moveplanner_core::model::{BoundMode, MoveScenario, TravelerSpec};
use moveplanner_core::routing::{calc_drive_plan, calc_truck_tour_miles};
use moveplanner_core::solver::{pick_winner, run_sensitivity, solve};
use moveplanner_core::{
    calc_monthly_payment, CROSS_COUNTRY_YAML, REGIONAL_RELOCATION_YAML, PurchaseQuote,
};

#[test]
fn loan_matches_python_oracle() {
    let pmt = calc_monthly_payment(20000.0, 0.06, 60);
    assert!((pmt - 386.656031).abs() < 1e-4, "pmt={pmt}");

    let quote = PurchaseQuote {
        price_usd: 31000.0,
        tax_frac: 0.102,
        doc_fee_usd: 200.0,
        registration_usd: 320.0,
    };
    let analysis = quote.analyze(5000.0, 0.06, 60);
    assert!((analysis.out_the_door_usd - 34682.0).abs() < 1e-4);
    assert!((analysis.financed_usd - 29682.0).abs() < 1e-4);
    assert!((analysis.monthly_payment_usd - 573.836215).abs() < 1e-4);
    assert!((analysis.total_interest_usd - 4748.1729).abs() < 1e-2);
}

#[test]
fn cross_country_solve_matches_python_oracle_and_speed_target() {
    let scen = MoveScenario::from_yaml(CROSS_COUNTRY_YAML).expect("valid preset");
    let t0 = Instant::now();
    let out = solve(&scen, BoundMode::Expected, false);
    let win = pick_winner(&scen, &out);
    let sens = run_sensitivity(&scen);
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    assert!(elapsed_ms < 500.0, "solve+winner+sensitivity took {elapsed_ms:.2} ms");
    assert!(!sens.is_empty());
    assert_eq!(out.n_feasible, out.plans.len());
    assert!(out.plans.len() >= 10);

    let winner = win.winner.expect("winner exists");
    assert!((winner.total_usd - 3947.3364).abs() < 0.05, "winner={}", winner.total_usd);
    assert_eq!(winner.days, 4);
    assert!((winner.drive_h - 41.8).abs() < 0.01);

    let top3: Vec<f64> = out.plans.iter().take(3).map(|p| p.total_usd).collect();
    assert!((top3[0] - 3747.0405).abs() < 0.05, "top0={}", top3[0]);
    assert!((top3[2] - 3922.7247).abs() < 0.05, "top2={}", top3[2]);

    // When clearing secondary vehicle breakdown risk to match single-car legacy formula, totals match to $0.0001
    let mut legacy_eq = scen.clone();
    legacy_eq.vehicles[1].condition_risk_trip = 0.0;
    let eq_out = solve(&legacy_eq, BoundMode::Expected, false);
    let eq_win = pick_winner(&legacy_eq, &eq_out).winner.expect("legacy eq winner");
    assert!((eq_win.total_usd - 3943.336364).abs() < 1e-4, "eq_win={}", eq_win.total_usd);
    assert!((eq_out.plans[0].total_usd - 3743.0405).abs() < 1e-3);
    assert!((eq_out.plans[2].total_usd - 3918.7247).abs() < 1e-3);
}

#[test]
fn regional_single_traveler_and_three_travelers_generalize_cleanly() {
    let regional = MoveScenario::from_yaml(REGIONAL_RELOCATION_YAML).expect("valid regional");
    let reg_out = solve(&regional, BoundMode::Expected, false);
    assert!(!reg_out.plans.is_empty());
    for pair in reg_out.plans.windows(2) {
        assert!(pair[0].total_usd <= pair[1].total_usd + 1e-6);
        let sum_lines: f64 = pair[0].cost_lines.values().sum();
        assert!((sum_lines - pair[0].total_usd).abs() < 1e-6);
    }

    let mut three = MoveScenario::from_yaml(CROSS_COUNTRY_YAML).expect("valid preset");
    three.travelers.push(TravelerSpec {
        id: "driver_three".into(),
        name: "Traveler C".into(),
        max_drive_h_per_day: 10.0,
        max_solo_drive_h_per_day: 9.0,
        can_drive_truck: false,
        age_under_25: false,
        solo_driving_penalty_usd: 0.0,
        require_solo_margin: false,
        min_savings_usd: 0.0,
        min_savings_frac: 0.0,
    });
    let out3 = solve(&three, BoundMode::Expected, false);
    assert!(!out3.plans.is_empty());
}

#[test]
fn routing_and_csv_inventory_helpers() {
    let scen = MoveScenario::from_yaml(CROSS_COUNTRY_YAML).expect("valid preset");
    assert_eq!(calc_truck_tour_miles(&scen.market, &[], "hub_alpha"), 0.0);
    let dp = calc_drive_plan(
        &scen,
        true,
        false,
        false,
        11.0,
        &scen.market.routes[0],
        &scen.market.staging[0],
    );
    assert!((dp.drive_h - 38.980645).abs() < 1e-4, "drive_h={}", dp.drive_h);
    assert_eq!(dp.days, 4);

    let csv_data = "id,name,qty,cuft_each,lb_each,essential,fragile,decision,location,replace_new_usd,replace_used_usd,resale_usd,p_sell\nchair,Chair,2,12,25,false,false,optimize,origin,240,110,60,0.5\n";
    let parsed = MoveScenario::parse_inventory_csv(csv_data).expect("valid csv");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "chair");
}
