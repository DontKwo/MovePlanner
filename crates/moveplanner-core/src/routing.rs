use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Duration, NaiveDate, Weekday};

use crate::model::{
    BoundMode, FuelKind, ItemDecision, MarketConfig, MoveScenario, RouteSpec, StagingSpec,
    VehicleFate,
};

#[derive(Debug, Clone)]
pub struct DriveMetrics {
    pub drive_h: f64,
    pub days: i64,
    pub cap_h: f64,
    pub speed_mph: f64,
    pub miles: f64,
}

pub fn parse_date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid fallback date"))
}

pub fn add_business_days(start: NaiveDate, n_days: f64, holidays: &BTreeSet<NaiveDate>) -> NaiveDate {
    let mut current = start;
    let mut left = (n_days - 1e-9).ceil().max(0.0) as i64;
    while left > 0 {
        current += Duration::days(1);
        let wd = current.weekday();
        if !matches!(wd, Weekday::Sat | Weekday::Sun) && !holidays.contains(&current) {
            left -= 1;
        }
    }
    current
}

pub fn route_for_staging(route: &RouteSpec, staging: &StagingSpec) -> RouteSpec {
    let delta_mi = staging
        .route_delta_mi
        .get(&route.family)
        .copied()
        .unwrap_or(0.0);
    if delta_mi == 0.0 {
        return route.clone();
    }
    let mut shifted = route.clone();
    shifted.miles += delta_mi;
    if let Some(first) = shifted.segments.first_mut() {
        first.miles += delta_mi;
    }
    shifted
}

pub fn fuel_price_for(market: &MarketConfig, region: &str, fuel: FuelKind, mode: BoundMode) -> f64 {
    let row = market
        .fuel_usd_per_gal
        .get(region)
        .or_else(|| market.fuel_usd_per_gal.get(&market.default_fuel_region));
    match row {
        Some(r) => r.resolve(mode)[fuel.column_index()],
        None => 3.50,
    }
}

pub fn calc_leg_miles(market: &MarketConfig, start: &str, end: &str) -> f64 {
    if start == end {
        return 0.0;
    }
    let (a, b) = if start < end { (start, end) } else { (end, start) };
    market
        .distances_mi
        .get(&format!("{a}-{b}"))
        .copied()
        .unwrap_or(0.0)
}

pub fn calc_truck_tour_miles(market: &MarketConfig, origins: &[String], here: &str) -> f64 {
    if origins.is_empty() {
        return 0.0;
    }
    let mut left: Vec<String> = origins.to_vec();
    left.sort_by(|a, b| {
        calc_leg_miles(market, b, here).total_cmp(&calc_leg_miles(market, a, here))
    });
    let mut current = left.remove(0);
    let mut miles = 0.0;
    while !left.is_empty() {
        left.sort_by(|a, b| {
            calc_leg_miles(market, &current, a).total_cmp(&calc_leg_miles(market, &current, b))
        });
        let nxt = left.remove(0);
        miles += calc_leg_miles(market, &current, &nxt);
        current = nxt;
    }
    miles + calc_leg_miles(market, &current, here)
}

pub fn calc_staging_haul(
    scen: &MoveScenario,
    staging: &StagingSpec,
    taken_optional: &[String],
    mode: BoundMode,
) -> (f64, String) {
    if staging.truck_only {
        return (0.0, "the moving truck picks up at each address".into());
    }
    let market = &scen.market;
    let haul = &market.staging_haul;
    let here = &staging.location;
    let shuttle_car = market
        .shuttle_vehicle_id
        .as_deref()
        .and_then(|id| scen.vehicles.iter().find(|v| v.id == id))
        .or_else(|| scen.vehicles.first());

    let (fuel_kind, mpg_hwy) = match shuttle_car {
        Some(v) => (v.fuel, v.mpg_hwy.max(1.0)),
        None => (FuelKind::Regular, 25.0),
    };
    let fuel_per_mi = fuel_price_for(market, &market.default_fuel_region, fuel_kind, mode) / mpg_hwy;

    let margin = 1.0 + scen.cargo.inventory_margin_frac;
    let opt_set: BTreeSet<&str> = taken_optional.iter().map(String::as_str).collect();
    let mut loc_vols: BTreeMap<&str, (f64, bool)> = BTreeMap::new();
    for it in &scen.inventory {
        if it.decision == ItemDecision::Take || opt_set.contains(it.id.as_str()) {
            let entry = loc_vols.entry(it.location.as_str()).or_insert((0.0, false));
            entry.0 += it.qty * it.cuft_each * margin;
            if it.cuft_each > scen.cargo.bulky_threshold_cuft {
                entry.1 = true;
            }
        }
    }

    let mut car_usd = 0.0;
    let mut car_runs = 0i64;
    let mut needs_truck = false;
    let mut origins: Vec<String> = Vec::new();
    for (loc, (cuft, bulky)) in loc_vols {
        if loc == here || cuft <= 0.0 {
            continue;
        }
        let dist_mi = calc_leg_miles(market, loc, here);
        let loads = (cuft / haul.car_load_cuft.max(1.0)).ceil() as i64;
        car_usd += (2 * loads - 1) as f64 * dist_mi * fuel_per_mi
            + ((loads - 1) as f64) * haul.extra_run_hassle_usd;
        car_runs += loads;
        needs_truck = needs_truck || bulky;
        origins.push(loc.to_string());
    }
    let tour_mi = calc_truck_tour_miles(market, &origins, here);
    let truck_fuel_per_mi = fuel_price_for(market, &market.default_fuel_region, FuelKind::Regular, mode) / haul.local_truck_mpg.max(1.0);
    let truck_usd = haul.local_truck_usd + tour_mi * truck_fuel_per_mi + tour_mi * haul.local_truck_mile_usd;
    if car_runs == 0 {
        return (0.0, "everything is already at the staging point".into());
    }
    if needs_truck || truck_usd < car_usd {
        return (
            truck_usd,
            format!("local one-way truck gathers items ({tour_mi:.0} mi)"),
        );
    }
    (car_usd, format!("{car_runs} car loads to the staging point"))
}

pub fn calc_drive_plan(
    scen: &MoveScenario,
    has_road: bool,
    has_truck: bool,
    has_towing_or_trailer: bool,
    cap_h: f64,
    route: &RouteSpec,
    staging: &StagingSpec,
) -> DriveMetrics {
    if !has_road || cap_h <= 0.0 {
        return DriveMetrics {
            drive_h: 0.0,
            days: 1,
            cap_h: 0.0,
            speed_mph: 0.0,
            miles: 0.0,
        };
    }
    let mut speed = scen.trip.moving_speed_car_mph;
    if has_truck {
        speed = speed.min(scen.trip.moving_speed_truck_mph);
    }
    if has_towing_or_trailer {
        speed = speed.min(scen.trip.moving_speed_towing_mph);
    }
    let miles = route.miles + if has_truck { staging.extra_truck_miles } else { 0.0 };
    let drive_h = miles / speed * (1.0 + scen.trip.stop_overhead_frac);
    let days = (drive_h / cap_h - 1e-9).ceil() as i64 + staging.extra_days;
    DriveMetrics {
        drive_h,
        days,
        cap_h,
        speed_mph: speed,
        miles,
    }
}

pub fn calc_car_arrival_penalty(
    scen: &MoveScenario,
    fates: &[(String, VehicleFate)],
    arrive: NaiveDate,
) -> (f64, String) {
    let depart = parse_date(&scen.dates.earliest_departure);
    let ship = &scen.market.car_ship;
    let mut arrivals: Vec<NaiveDate> = Vec::new();
    let mut sold_ids: BTreeSet<&str> = BTreeSet::new();
    let mut has_replacement_bought_at_origin = false;

    for (vid, fate) in fates {
        match fate {
            VehicleFate::Drive | VehicleFate::Tow => arrivals.push(arrive),
            VehicleFate::ShipOpen | VehicleFate::ShipEnclosed => {
                let offset = ship.pickup_window_days + ship.transit_days - ship.ship_lead_days;
                arrivals.push(depart + Duration::days(offset));
            }
            VehicleFate::SellAtOrigin => {
                sold_ids.insert(vid.as_str());
            }
            VehicleFate::BuyAtDest => {}
        }
        if let Some(v) = scen.vehicles.iter().find(|v| &v.id == vid) {
            if v.replacement.is_some() && *fate != VehicleFate::BuyAtDest {
                has_replacement_bought_at_origin = true;
            }
        }
    }

    if !sold_ids.is_empty() && !has_replacement_bought_at_origin {
        arrivals.push(arrive + Duration::days(2));
    }
    arrivals.sort();

    let work = parse_date(&scen.dates.latest_arrival) + Duration::days(1);
    let mut usd = 0.0;
    if let Some(&first) = arrivals.first() {
        let gap = (first - work).num_days() + 1;
        if gap > 0 {
            usd += (gap as f64) * scen.market.rideshare.no_car_usd_per_day;
        }
    }
    if let Some(&second) = arrivals.get(1) {
        let grace_date = work + Duration::days(scen.dates.second_car_grace_days);
        let gap = (second - grace_date).num_days();
        if gap > 0 {
            usd += (gap as f64) * scen.market.rideshare.one_car_usd_per_day;
        }
    }
    let note = arrivals
        .iter()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .collect::<Vec<_>>()
        .join(", ");
    (usd, note)
}
