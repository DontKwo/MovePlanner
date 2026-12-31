use std::collections::{BTreeMap, BTreeSet};

use chrono::Duration;
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::cargo::{
    build_vehicle_pools, calc_cargo_buys, choose_furniture, CargoFillResult,
};
use crate::model::{
    BoundMode, CargoServiceSpec, MoveScenario, RangeValue, RouteSpec, StagingSpec, TowGearSpec,
    TrailerSpec, TruckSpec, VehicleFate, VehicleSpec,
};
use crate::routing::{
    add_business_days, calc_car_arrival_penalty, calc_drive_plan, calc_staging_haul,
    fuel_price_for, parse_date, route_for_staging,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TowItemSummary {
    pub car_id: String,
    pub by_vehicle: String,
    pub gear_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleConfigSummary {
    pub label: String,
    pub mode_label: String,
    pub road_vehicles: Vec<String>,
    pub truck_id: Option<String>,
    pub roof_box_on: Option<String>,
    pub trailer_id: Option<String>,
    pub tows: Vec<TowItemSummary>,
    pub vehicle_fates: BTreeMap<String, String>,
    pub flyer_count: usize,
    pub road_people_count: usize,
    pub solo_margin_flagged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanResult {
    pub label: String,
    pub display_label: String,
    pub config: VehicleConfigSummary,
    pub service_id: Option<String>,
    pub service_name: Option<String>,
    pub staging_id: String,
    pub route_id: String,
    pub cost_lines: BTreeMap<String, f64>,
    pub total_usd: f64,
    pub days: i64,
    pub drive_h: f64,
    pub cap_h: f64,
    pub arrive: String,
    pub cargo_arrive: String,
    pub car_note: String,
    pub staging_note: String,
    pub flags: Vec<String>,
    pub take_furniture: Vec<String>,
    pub cargo_cuft: f64,
    pub cargo_lb: f64,
    pub effort: f64,
    pub solo_margin_flagged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectionEntry {
    pub reason: String,
    pub count: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SolveOutput {
    pub plans: Vec<PlanResult>,
    pub rejected: Vec<RejectionEntry>,
    pub n_configs: usize,
    pub n_eval: usize,
    pub n_feasible: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinnerSelection {
    pub winner: Option<PlanResult>,
    pub solo_best: Option<PlanResult>,
    pub solo_saving_usd: f64,
    pub solo_strong: bool,
    pub range_lo_usd: f64,
    pub range_hi_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensitivityRow {
    pub case_name: String,
    pub winner_label: Option<String>,
    pub total_usd: Option<f64>,
    pub delta_usd: f64,
    pub changed: bool,
}

#[derive(Debug, Clone)]
struct TowAssignment<'a> {
    car_idx: usize,
    by_id: String,
    gear: &'a TowGearSpec,
}

#[derive(Debug, Clone)]
struct CandidateConfig<'a> {
    fates: Vec<(String, VehicleFate)>,
    truck: Option<&'a TruckSpec>,
    road: Vec<String>,
    crew_mode_label: String,
    crew_human_note: Option<String>,
    driver_cap_h: f64,
    shared_mode: bool,
    flyer_indices: Vec<usize>,
    road_people: usize,
    solo_margin_flagged: bool,
    tows: Vec<TowAssignment<'a>>,
    trailer: Option<(&'a TrailerSpec, String, f64)>,
    roof_box_on: Option<String>,
    config_label: String,
}

#[derive(Debug, Clone)]
struct CrewAssignment {
    mode_label: String,
    human_note: Option<String>,
    shared_mode: bool,
    flyer_indices: Vec<usize>,
    driver_cap_h: f64,
    solo_margin_flagged: bool,
}

fn push_rejection(
    map: &mut BTreeMap<String, (usize, Vec<String>)>,
    reason: &str,
    label: &str,
) {
    let entry = map.entry(reason.to_string()).or_insert_with(|| (0, Vec::new()));
    entry.0 += 1;
    if entry.1.len() < 3 {
        entry.1.push(label.to_string());
    }
}

fn assign_solo_permutations(
    road: &[String],
    traveler_indices: &[usize],
    scen: &MoveScenario,
    pos: usize,
    used: &mut Vec<bool>,
    current: &mut Vec<(String, usize)>,
    out: &mut Vec<Vec<(String, usize)>>,
) {
    if pos == road.len() {
        out.push(current.clone());
        return;
    }
    let veh = &road[pos];
    for (slot, &t_idx) in traveler_indices.iter().enumerate() {
        if used[slot] {
            continue;
        }
        if veh == "truck" && !scen.travelers[t_idx].can_drive_truck {
            continue;
        }
        used[slot] = true;
        current.push((veh.clone(), t_idx));
        assign_solo_permutations(road, traveler_indices, scen, pos + 1, used, current, out);
        current.pop();
        used[slot] = false;
    }
}

fn generate_crew_modes(scen: &MoveScenario, road: &[String]) -> Vec<CrewAssignment> {
    let n_trav = scen.travelers.len();
    let mut modes = Vec::new();
    if road.is_empty() {
        modes.push(CrewAssignment {
            mode_label: if n_trav == 1 { "fly" } else { "both_fly" }.into(),
            human_note: None,
            shared_mode: false,
            flyer_indices: (0..n_trav).collect(),
            driver_cap_h: 0.0,
            solo_margin_flagged: false,
        });
        return modes;
    }

    if n_trav >= 2 && road.len() == 1 {
        let truck_ok = road[0] != "truck" || scen.travelers.iter().any(|t| t.can_drive_truck);
        if truck_ok {
            let cap = scen
                .travelers
                .iter()
                .map(|t| t.max_drive_h_per_day)
                .fold(0.0_f64, f64::max);
            modes.push(CrewAssignment {
                mode_label: "together".into(),
                human_note: None,
                shared_mode: true,
                flyer_indices: Vec::new(),
                driver_cap_h: cap,
                solo_margin_flagged: false,
            });
        }
    }

    let r = road.len();
    if r <= n_trav {
        let mut subsets = Vec::new();
        let mask_limit = 1usize << n_trav;
        for mask in 1..mask_limit {
            if mask.count_ones() as usize != r {
                continue;
            }
            let drivers: Vec<usize> = (0..n_trav).filter(|&i| (mask & (1 << i)) != 0).collect();
            let flyers: Vec<usize> = (0..n_trav).filter(|&i| (mask & (1 << i)) == 0).collect();
            subsets.push((drivers, flyers));
        }

        for (drivers, flyers) in subsets {
            let mut perms = Vec::new();
            let mut used = vec![false; drivers.len()];
            let mut cur = Vec::with_capacity(r);
            assign_solo_permutations(road, &drivers, scen, 0, &mut used, &mut cur, &mut perms);
            for perm in perms {
                let mut cap_h = f64::INFINITY;
                let mut flagged = false;
                for (_, t_idx) in &perm {
                    let tr = &scen.travelers[*t_idx];
                    cap_h = cap_h.min(tr.max_solo_drive_h_per_day);
                    if tr.require_solo_margin {
                        flagged = true;
                    }
                }
                let mode_label = if n_trav == 1 {
                    "solo_drive".into()
                } else if r == n_trav {
                    "caravan".into()
                } else {
                    let drv_names: Vec<&str> = perm
                        .iter()
                        .map(|(_, i)| scen.travelers[*i].id.as_str())
                        .collect();
                    let fly_names: Vec<&str> = flyers
                        .iter()
                        .map(|&i| scen.travelers[i].id.as_str())
                        .collect();
                    format!("{}_drive_{}_fly", drv_names.join("+"), fly_names.join("+"))
                };
                let perm_note: String = perm.iter().map(|(veh, i)| format!("{} drives {}", scen.travelers[*i].name, veh)).collect::<Vec<_>>().join(", ");
                modes.push(CrewAssignment {
                    mode_label,
                    human_note: Some(perm_note),
                    shared_mode: false,
                    flyer_indices: flyers.clone(),
                    driver_cap_h: cap_h,
                    solo_margin_flagged: flagged,
                });
            }
        }
    }
    modes
}

fn enumerate_fates(
    vehicles: &[VehicleSpec],
    idx: usize,
    cur: &mut Vec<(usize, VehicleFate)>,
    out: &mut Vec<Vec<(usize, VehicleFate)>>,
) {
    if idx == vehicles.len() {
        let mut active: Vec<(usize, VehicleFate)> = Vec::new();
        let mut sold_ids: BTreeSet<&str> = BTreeSet::new();
        for &(v_idx, fate) in cur.iter() {
            if fate == VehicleFate::SellAtOrigin {
                sold_ids.insert(vehicles[v_idx].id.as_str());
            }
        }
        let mut valid = true;
        for &(v_idx, fate) in cur.iter() {
            let veh = &vehicles[v_idx];
            if let Some(rep) = &veh.replacement {
                if let Some(dep) = &rep.depends_on_selling_vehicle {
                    let dep_sold = sold_ids.contains(dep.as_str());
                    if !dep_sold && fate != VehicleFate::BuyAtDest {
                        valid = false;
                        break;
                    }
                    if !dep_sold && fate == VehicleFate::BuyAtDest {
                        continue;
                    }
                }
            }
            active.push((v_idx, fate));
        }
        if valid {
            out.push(active);
        }
        return;
    }
    for &fate in &vehicles[idx].allowed_fates {
        cur.push((idx, fate));
        enumerate_fates(vehicles, idx + 1, cur, out);
        cur.pop();
    }
}

fn legal_tow_assignments<'a>(
    scen: &'a MoveScenario,
    towed_indices: &[usize],
    road: &[String],
    truck: Option<&'a TruckSpec>,
) -> Vec<Vec<TowAssignment<'a>>> {
    if towed_indices.is_empty() {
        return vec![Vec::new()];
    }
    if road.len() < towed_indices.len() || scen.market.tow_gear.is_empty() {
        return Vec::new();
    }
    let mut veh_combos: Vec<Vec<String>> = Vec::new();
    fn pick_towers(
        road: &[String],
        need: usize,
        used: &mut Vec<bool>,
        cur: &mut Vec<String>,
        out: &mut Vec<Vec<String>>,
    ) {
        if cur.len() == need {
            out.push(cur.clone());
            return;
        }
        for (i, v) in road.iter().enumerate() {
            if used[i] {
                continue;
            }
            used[i] = true;
            cur.push(v.clone());
            pick_towers(road, need, used, cur, out);
            cur.pop();
            used[i] = false;
        }
    }
    let mut used = vec![false; road.len()];
    let mut cur_t = Vec::new();
    pick_towers(road, towed_indices.len(), &mut used, &mut cur_t, &mut veh_combos);

    let gears = &scen.market.tow_gear;
    let mut out = Vec::new();
    for combo in veh_combos {
        let mut gear_idx = vec![0usize; towed_indices.len()];
        loop {
            let mut items = Vec::with_capacity(towed_indices.len());
            let mut ok = true;
            for (pos, &car_idx) in towed_indices.iter().enumerate() {
                let car = &scen.vehicles[car_idx];
                let tower_id = &combo[pos];
                let gear = &gears[gear_idx[pos]];
                if car.curb_lb > gear.max_car_lb {
                    ok = false;
                    break;
                }
                if tower_id == "truck" {
                    let Some(trk) = truck else {
                        ok = false;
                        break;
                    };
                    if !trk.can_tow
                        || gear.company != trk.company
                        || car.curb_lb + gear.empty_lb > trk.tow_limit_lb
                    {
                        ok = false;
                        break;
                    }
                } else {
                    if gear.truck_required {
                        ok = false;
                        break;
                    }
                    let Some(tower) = scen.vehicles.iter().find(|v| &v.id == tower_id) else {
                        ok = false;
                        break;
                    };
                    if tower.tow_rating_lb < car.curb_lb + gear.empty_lb {
                        ok = false;
                        break;
                    }
                    if gear.tower_curb_exceeds_load
                        && tower.curb_lb <= car.curb_lb + gear.empty_lb
                    {
                        ok = false;
                        break;
                    }
                }
                items.push(TowAssignment {
                    car_idx,
                    by_id: tower_id.clone(),
                    gear,
                });
            }
            if ok {
                out.push(items);
            }
            let mut k = towed_indices.len();
            while k > 0 {
                k -= 1;
                gear_idx[k] += 1;
                if gear_idx[k] < gears.len() {
                    break;
                }
                gear_idx[k] = 0;
                if k == 0 {
                    return out;
                }
            }
        }
    }
    out
}

fn legal_trailer_options<'a>(
    scen: &'a MoveScenario,
    free_hitches: &[String],
    truck: Option<&'a TruckSpec>,
) -> Vec<Option<(&'a TrailerSpec, String, f64)>> {
    let mut out = vec![None];
    for veh in free_hitches {
        for trl in &scen.market.trailers {
            let payload = if veh == "truck" {
                let Some(trk) = truck else { continue };
                if trl.company != trk.company {
                    continue;
                }
                trl.payload_lb
            } else {
                let Some(tower) = scen.vehicles.iter().find(|v| &v.id == veh) else {
                    continue;
                };
                if tower.tow_rating_lb <= 0.0 || tower.tongue_limit_lb <= 0.0 || trl.tongue_frac <= 0.0 {
                    continue;
                }
                let rating_room = tower.tow_rating_lb - trl.empty_lb;
                let tongue_room = tower.tongue_limit_lb / trl.tongue_frac - trl.empty_lb;
                let p = trl.payload_lb.min(rating_room).min(tongue_room);
                if p < 200.0 {
                    continue;
                }
                p
            };
            out.push(Some((trl, veh.clone(), payload)));
        }
    }
    out
}

fn enumerate_configs<'a>(
    scen: &'a MoveScenario,
    rejected: &mut BTreeMap<String, (usize, Vec<String>)>,
) -> Vec<CandidateConfig<'a>> {
    let mut fate_lists = Vec::new();
    let mut cur = Vec::new();
    enumerate_fates(&scen.vehicles, 0, &mut cur, &mut fate_lists);

    let mut trucks: Vec<Option<&'a TruckSpec>> = vec![None];
    for t in &scen.market.trucks {
        trucks.push(Some(t));
    }

    let mut configs = Vec::new();
    for raw_fates in fate_lists {
        for &truck in &trucks {
            let driven: Vec<String> = raw_fates
                .iter()
                .filter(|(_, f)| *f == VehicleFate::Drive)
                .map(|(i, _)| scen.vehicles[*i].id.clone())
                .collect();
            let mut road = driven.clone();
            if truck.is_some() {
                road.push("truck".into());
            }

            let fate_desc: String = raw_fates.iter().map(|(i, f)| format!("{}:{}", scen.vehicles[*i].id, f.as_str())).collect::<Vec<_>>().join("|");
            let label = format!("{fate_desc}|truck:{}", truck.map_or("-", |t| t.id.as_str()));

            if road.len() > scen.travelers.len() {
                push_rejection(rejected, "vehicle count exceeds available drivers", &label);
                continue;
            }
            let crew_modes = generate_crew_modes(scen, &road);
            if crew_modes.is_empty() {
                push_rejection(
                    rejected,
                    "no traveler eligible to drive chosen vehicle set",
                    &label,
                );
                continue;
            }

            let towed: Vec<usize> = raw_fates
                .iter()
                .filter(|(_, f)| *f == VehicleFate::Tow)
                .map(|(i, _)| *i)
                .collect();
            let tow_choices = legal_tow_assignments(scen, &towed, &road, truck);
            if tow_choices.is_empty() {
                push_rejection(
                    rejected,
                    "no legal tow vehicle/gear for a towed car",
                    &label,
                );
                continue;
            }

            let fates: Vec<(String, VehicleFate)> = raw_fates
                .iter()
                .map(|(i, f)| (scen.vehicles[*i].id.clone(), *f))
                .collect();

            for crew in crew_modes {
                for tows in &tow_choices {
                    let towed_by: BTreeSet<&str> =
                        tows.iter().map(|t| t.by_id.as_str()).collect();
                    let free_hitches: Vec<String> = road
                        .iter()
                        .filter(|v| !towed_by.contains(v.as_str()))
                        .cloned()
                        .collect();
                    let trailers = legal_trailer_options(scen, &free_hitches, truck);
                    let mut roofs: Vec<Option<String>> = vec![None];
                    for d in &driven {
                        roofs.push(Some(d.clone()));
                    }
                    for trailer in &trailers {
                        for roof in &roofs {
                            configs.push(CandidateConfig {
                                fates: fates.clone(),
                                truck,
                                road: road.clone(),
                                crew_mode_label: crew.mode_label.clone(),
                                crew_human_note: crew.human_note.clone(),
                                driver_cap_h: crew.driver_cap_h,
                                shared_mode: crew.shared_mode,
                                flyer_indices: crew.flyer_indices.clone(),
                                road_people: scen.travelers.len() - crew.flyer_indices.len(),
                                solo_margin_flagged: crew.solo_margin_flagged,
                                tows: tows.clone(),
                                trailer: trailer.clone(),
                                roof_box_on: roof.clone(),
                                config_label: label.clone(),
                            });
                        }
                    }
                }
            }
        }
    }
    configs
}

fn origin_price(price: &RangeValue, by_origin: &BTreeMap<String, RangeValue>, origin: &str, mode: BoundMode) -> f64 {
    by_origin.get(origin).unwrap_or(price).resolve(mode)
}

fn evaluate_candidate(
    scen: &MoveScenario,
    cfg: &CandidateConfig<'_>,
    service: Option<&CargoServiceSpec>,
    staging: &StagingSpec,
    route: &RouteSpec,
    taken: &[String],
    fill: &CargoFillResult,
    furniture_replace_usd: f64,
    mode: BoundMode,
) -> Result<PlanResult, Vec<String>> {
    let mut infeasible = Vec::new();
    if !fill.ok {
        infeasible.push(
            fill.reason
                .clone()
                .unwrap_or_else(|| "cargo does not fit".into()),
        );
    }
    if staging.truck_only && cfg.truck.is_none() {
        infeasible.push("staging option needs a truck".into());
    }
    let has_tow_or_trailer = !cfg.tows.is_empty() || cfg.trailer.is_some();
    let drive = calc_drive_plan(
        scen,
        !cfg.road.is_empty(),
        cfg.truck.is_some(),
        has_tow_or_trailer,
        cfg.driver_cap_h,
        route,
        staging,
    );
    let depart = parse_date(&scen.dates.earliest_departure);
    let latest = parse_date(&scen.dates.latest_arrival);
    let window_days = ((latest - depart).num_days() + 1).min(scen.dates.max_trip_days);
    if !cfg.road.is_empty() && drive.days + scen.trip.buffer_days_required > window_days {
        infeasible.push("does not fit the travel window with a weather buffer".into());
    }

    let mut cost: BTreeMap<String, f64> = BTreeMap::new();
    let mut flags: Vec<String> = Vec::new();
    if cfg.solo_margin_flagged {
        flags.push("solo driver margin check applies".into());
    }

    let towed_set: BTreeSet<&str> = cfg.tows.iter().map(|t| t.by_id.as_str()).collect();
    for veh in &cfg.road {
        let (fuel, mpg, extra_mi) = if veh == "truck" {
            let trk = cfg.truck.expect("truck present");
            let is_towing = towed_set.contains("truck")
                || cfg
                    .trailer
                    .as_ref()
                    .is_some_and(|(_, by, _)| by == "truck");
            let m = if is_towing { trk.mpg_towing } else { trk.mpg };
            (trk.fuel, m, staging.extra_truck_miles)
        } else {
            let car = scen
                .vehicles
                .iter()
                .find(|v| &v.id == veh)
                .expect("vehicle exists");
            let mut m = car.mpg_hwy;
            if towed_set.contains(veh.as_str()) {
                m = car.mpg_towing_heavy;
            } else if cfg
                .trailer
                .as_ref()
                .is_some_and(|(_, by, _)| by == veh)
            {
                m = car.mpg_towing_light;
            }
            if cfg.roof_box_on.as_deref() == Some(veh.as_str()) {
                m *= 1.0 - scen.market.roof_box.mpg_penalty_frac;
            }
            (car.fuel, m.max(1.0), 0.0)
        };
        let mut usd = 0.0;
        for seg in &route.segments {
            usd += seg.miles * fuel_price_for(&scen.market, &seg.region, fuel, mode) / mpg;
        }
        usd += extra_mi
            * fuel_price_for(&scen.market, &scen.market.default_fuel_region, fuel, mode)
            / mpg;
        cost.insert(format!("fuel {veh}"), usd);
    }

    let (haul_usd, haul_note) = calc_staging_haul(scen, staging, taken, mode);
    cost.insert("gather items at staging point".into(), haul_usd);
    if staging.extra_cost_usd > 0.0 {
        cost.insert("pre-staging side trip".into(), staging.extra_cost_usd);
    }

    let origin = &staging.dispatch_origin;
    if let Some(trk) = cfg.truck {
        let included_mi = trk
            .included_mi_by_origin
            .get(origin)
            .copied()
            .unwrap_or(trk.included_miles);
        let over_mi = (drive.miles - included_mi).max(0.0);
        let base_usd = origin_price(&trk.price_usd, &trk.price_by_origin, origin, mode) * (1.0 + trk.tax_frac);
        cost.insert(
            "truck rental".into(),
            base_usd + over_mi * trk.extra_mile_usd + trk.fees_usd,
        );
        cost.insert("truck damage cover".into(), trk.damage_cover_usd);
        if scen.travelers.iter().any(|t| t.age_under_25) && trk.min_age > 18 {
            cost.insert("truck under-25 fee".into(), trk.age_fee_usd);
            if !trk.age_flag.is_empty() {
                flags.push(trk.age_flag.clone());
            }
        }
    }

    let mut hitch_needed: BTreeSet<String> = BTreeSet::new();
    for tow in &cfg.tows {
        let car_id = &scen.vehicles[tow.car_idx].id;
        let tow_usd = origin_price(&tow.gear.price_usd, &tow.gear.price_by_origin, origin, mode) * (1.0 + tow.gear.tax_frac);
        cost.insert(format!("tow gear for {car_id}"), tow_usd);
        if tow.by_id != "truck" {
            hitch_needed.insert(tow.by_id.clone());
        }
    }
    if let Some((trl, by_veh, _)) = &cfg.trailer {
        let trl_usd = origin_price(&trl.price_usd, &trl.price_by_origin, origin, mode) * (1.0 + trl.tax_frac);
        cost.insert(format!("trailer {}", trl.id), trl_usd);
        if !trl.flag.is_empty() {
            flags.push(trl.flag.clone());
        }
        if by_veh != "truck" {
            hitch_needed.insert(by_veh.clone());
        }
    }
    for vid in &hitch_needed {
        if let Some(v) = scen.vehicles.iter().find(|v| &v.id == vid) {
            if !v.has_hitch && v.hitch_install_usd > 0.0 {
                cost.insert(format!("hitch {vid}"), v.hitch_install_usd);
            }
        }
    }
    if cfg.roof_box_on.is_some() {
        cost.insert(
            "roof box".into(),
            scen.market.roof_box.net_usd.resolve(mode),
        );
    }

    let ship = &scen.market.car_ship;
    let shipped: Vec<(&str, VehicleFate)> = cfg
        .fates
        .iter()
        .filter(|(_, f)| f.is_shipped())
        .map(|(id, f)| (id.as_str(), *f))
        .collect();
    for (idx, (vid, fate)) in shipped.iter().enumerate() {
        let base = if *fate == VehicleFate::ShipOpen {
            ship.open_usd.resolve(mode)
        } else {
            ship.enclosed_usd.resolve(mode)
        };
        let disc = if idx > 0 { ship.second_car_discount_usd } else { 0.0 };
        cost.insert(format!("ship {vid}"), base - disc);
    }

    cost.insert("packing supplies".into(), scen.cargo.packing_supplies_usd);
    if fill.units > 0 {
        if let Some(svc) = service {
            if !svc.flag.is_empty() {
                flags.push(svc.flag.clone());
            }
            let unit_usd = svc
                .price_by_origin
                .get(origin)
                .unwrap_or(&svc.unit_usd)
                .resolve(mode);
            cost.insert(
                format!("{} x{}", svc.name, fill.units),
                svc.fixed_usd.resolve(mode) + (fill.units as f64) * unit_usd,
            );
        }
    }
    if fill.bags > 0 {
        let mut bags = Vec::new();
        for _ in &cfg.flyer_indices {
            bags.extend_from_slice(&scen.market.flight.bag_fees_usd);
        }
        bags.sort_by(|a, b| a.total_cmp(b));
        let bag_cost: f64 = bags.into_iter().take(fill.bags).sum();
        cost.insert(format!("checked bags x{}", fill.bags), bag_cost);
    }
    if fill.boxes > 0 {
        let box_usd = scen.market.small_services[0].unit_usd.resolve(mode);
        cost.insert(
            format!("shipped boxes x{}", fill.boxes),
            (fill.boxes as f64) * box_usd,
        );
    }

    for &f_idx in &cfg.flyer_indices {
        let t_name = &scen.travelers[f_idx].id;
        let fare = scen.market.flight.fare_usd.resolve(mode) + staging.flight_delta_usd;
        cost.insert(
            format!("flight {t_name}"),
            fare + scen.market.flight.dest_ground_usd,
        );
        cost.insert(
            format!("travel food {t_name}"),
            scen.market.flight.travel_day_food_usd,
        );
    }

    let nights = if !cfg.road.is_empty() {
        (drive.days - 1).max(0)
    } else {
        0
    };
    let rooms = if cfg.road_people > 0 { 1 } else { 0 };
    cost.insert(
        "hotels".into(),
        (nights * rooms) as f64 * scen.market.hotel.per_night_usd.resolve(mode),
    );
    cost.insert(
        "road food".into(),
        if !cfg.road.is_empty() {
            (drive.days * cfg.road_people as i64) as f64
                * scen.trip.food_incremental_usd_per_person_day
        } else {
            0.0
        },
    );
    cost.insert("furniture replacement net".into(), furniture_replace_usd);

    let sold_set: BTreeSet<&str> = cfg
        .fates
        .iter()
        .filter(|(_, f)| *f == VehicleFate::SellAtOrigin)
        .map(|(id, _)| id.as_str())
        .collect();
    for (vid, fate) in &cfg.fates {
        let v = scen.vehicles.iter().find(|v| &v.id == vid).expect("veh exists");
        if *fate == VehicleFate::SellAtOrigin {
            let dest_net = v.dest_sale_usd.resolve(mode) - v.dest_registration_usd;
            cost.insert(
                format!("{} sold at origin vs destination", v.name),
                dest_net - v.origin_sale_usd.resolve(mode),
            );
        } else if *fate == VehicleFate::Drive && v.condition_risk_trip > 0.0 && v.breakdown_cost_usd > 0.0 {
            cost.insert(
                format!("{} breakdown risk", v.name),
                v.condition_risk_trip * v.breakdown_cost_usd,
            );
        }
        if let Some(rep) = &v.replacement {
            let dep_sold = rep
                .depends_on_selling_vehicle
                .as_ref()
                .is_none_or(|d| sold_set.contains(d.as_str()));
            if dep_sold && *fate != VehicleFate::BuyAtDest {
                let tx_tax = rep.price_usd * (1.0 - rep.origin_discount_frac) * rep.origin_tax_frac;
                let wa_tax = rep.price_usd * rep.dest_tax_frac;
                let topup = if rep.dest_use_tax_credit {
                    (wa_tax - tx_tax).max(0.0)
                } else {
                    wa_tax
                };
                let price_gap = rep.price_usd * rep.origin_discount_frac;
                cost.insert(
                    format!("{} bought at origin vs destination", v.name),
                    tx_tax + topup - wa_tax - price_gap + rep.origin_extra_fees_usd,
                );
            }
        }
    }

    let delay_usd = scen.market.hotel.per_night_usd.resolve(mode) + (cfg.road_people as f64) * scen.trip.food_incremental_usd_per_person_day;
    if !cfg.road.is_empty() {
        cost.insert(
            "weather delay (expected)".into(),
            route.snow_delay_p * delay_usd,
        );
        let heavy = cfg.truck.is_some() || !cfg.tows.is_empty() || cfg.trailer.is_some();
        let fwd_driven = cfg.road.iter().any(|vid| {
            scen.vehicles
                .iter()
                .find(|v| &v.id == vid)
                .is_some_and(|v| v.chain_fwd_avg)
        });
        let mut chain_p = if heavy { route.chain_p_tow } else { route.chain_p_awd };
        if fwd_driven && !heavy {
            chain_p = (route.chain_p_tow + route.chain_p_awd) / 2.0;
        }
        cost.insert(
            "snow on the road (preference)".into(),
            route.snow_drive_p * scen.risk.snow_aversion_usd,
        );
        cost.insert(
            "chaining (preference)".into(),
            chain_p * scen.risk.chain_aversion_usd,
        );
        cost.insert(
            "snow exposure (high-elevation miles)".into(),
            route.mi_above_5000ft * scen.risk.high_mile_aversion_usd,
        );
        if route.hassle_usd > 0.0 {
            cost.insert("route hassle".into(), route.hassle_usd);
        }
        if cfg.truck.is_some() {
            cost.insert("truck chains".into(), scen.market.chains.truck_usd);
        }
        if !cfg.tows.is_empty() || cfg.trailer.is_some() {
            cost.insert(
                "trailer chains".into(),
                scen.market.chains.towing_extra_usd,
            );
        }
    }

    let arrive = if !cfg.road.is_empty() {
        depart + Duration::days(drive.days - 1)
    } else {
        depart
    };
    let (late_usd, car_note) = calc_car_arrival_penalty(scen, &cfg.fates, arrive);
    cost.insert("car-less days (rideshare)".into(), late_usd);

    let mut cargo_arrival = arrive;
    let ship_day = depart - Duration::days(scen.cargo.ship_lead_days);
    let holidays: BTreeSet<_> = scen.dates.holidays.iter().map(|s| parse_date(s)).collect();
    if fill.units > 0 {
        if let Some(svc) = service {
            let svc_arr = add_business_days(ship_day, svc.transit_business_days, &holidays);
            if svc_arr > cargo_arrival {
                cargo_arrival = svc_arr;
            }
            if svc.dest_refusal_p > 0.0 {
                cost.insert(
                    "container destination fallback (expected)".into(),
                    svc.dest_refusal_p * svc.dest_fallback_usd,
                );
            }
        }
    }
    if fill.boxes > 0 {
        let box_days = scen.market.small_services[0].transit_business_days;
        let box_arr = add_business_days(ship_day, box_days, &holidays);
        if box_arr > cargo_arrival {
            cargo_arrival = box_arr;
        }
    }

    if fill.fragile_in_freight_cuft > 0.0 {
        flags.push(format!(
            "{:.0} cu ft of fragile items ride in freight; pack carefully",
            fill.fragile_in_freight_cuft
        ));
    }
    if cargo_arrival > parse_date(&scen.dates.cargo_deadline) {
        infeasible.push("cargo arrives after the cargo deadline".into());
    }
    if fill.essential_overflow_cuft > 0.0 {
        flags.push(format!(
            "ship {:.0} cu ft of essentials by box/bag so they arrive on time",
            fill.essential_overflow_cuft
        ));
    }
    if !staging.note.is_empty() && !cfg.solo_margin_flagged && !cfg.road.is_empty() {
        flags.push(staging.note.clone());
    }
    if let Some(trk) = cfg.truck {
        if !trk.tow_flag.is_empty() && !cfg.tows.is_empty() {
            flags.push(trk.tow_flag.clone());
        }
    }
    if staging.permission_risk > 0.0 {
        flags.push(format!(
            "staging permission uncertain ({:.0}%)",
            staging.permission_risk * 100.0
        ));
        cost.insert(
            "staging refusal fallback (expected)".into(),
            staging.permission_risk * staging.refusal_fallback_usd,
        );
    }

    let mut label_parts = vec![cfg.crew_mode_label.replace('_', " ")];
    if let Some(trk) = cfg.truck {
        label_parts.push(format!("truck {}", trk.id));
    }
    for (vid, fate) in &cfg.fates {
        label_parts.push(format!("{vid}:{}", fate.as_str()));
    }
    for tow in &cfg.tows {
        label_parts.push(format!(
            "{} towed by {} on {}",
            scen.vehicles[tow.car_idx].id, tow.by_id, tow.gear.id
        ));
    }
    if let Some((trl, by_veh, _)) = &cfg.trailer {
        label_parts.push(format!("{} behind {by_veh}", trl.id));
    }
    if let Some(roof_veh) = &cfg.roof_box_on {
        label_parts.push(format!("roof box on {roof_veh}"));
    }
    if let Some(svc) = service {
        label_parts.push(svc.id.clone());
    }
    label_parts.push(staging.id.clone());
    label_parts.push(route.id.clone());
    let plan_label = label_parts.join(" | ");

    if !infeasible.is_empty() {
        return Err(infeasible);
    }

    let mut effort = 0.0;
    effort += 2.0 * (hitch_needed.len() as f64);
    effort += if cfg.truck.is_some() { 2.0 } else { 0.0 };
    effort += 1.5 * (cfg.tows.len() as f64);
    effort += if cfg.trailer.is_some() { 1.0 } else { 0.0 };
    effort += 0.5 * (shipped.len() as f64);
    for (vid, _) in &cfg.fates {
        if let Some(v) = scen.vehicles.iter().find(|v| &v.id == vid) {
            if let Some(rep) = &v.replacement {
                effort += rep.effort_points;
            }
        }
    }
    effort += 0.3 * (fill.boxes as f64);
    if fill.units > 0 {
        if let Some(svc) = service {
            effort += svc.effort_points;
        }
    }
    effort += 1.0 * (cfg.road.len() as f64);

    let total_usd: f64 = cost.values().sum();
    let fate_map: BTreeMap<String, String> = cfg
        .fates
        .iter()
        .map(|(k, f)| (k.clone(), f.as_str().into()))
        .collect();
    let tows_summary: Vec<TowItemSummary> = cfg
        .tows
        .iter()
        .map(|t| TowItemSummary {
            car_id: scen.vehicles[t.car_idx].id.clone(),
            by_vehicle: t.by_id.clone(),
            gear_id: t.gear.id.clone(),
        })
        .collect();

    let mode_display = if cfg.crew_mode_label == "caravan" {
        if let Some(driver_desc) = &cfg.crew_human_note {
            format!("Caravan ({driver_desc})")
        } else {
            "Caravan".into()
        }
    } else if cfg.crew_mode_label == "together" {
        "Drive Together".into()
    } else if cfg.crew_mode_label == "both_fly" || cfg.crew_mode_label == "fly" {
        "Fly All Travelers".into()
    } else {
        cfg.crew_mode_label.replace('_', " ")
    };
    let mut human_parts = vec![mode_display];
    if let Some(trk) = cfg.truck {
        human_parts.push(trk.name.clone());
    }
    for (vid, fate) in &cfg.fates {
        let vname = scen
            .vehicles
            .iter()
            .find(|v| &v.id == vid)
            .map_or(vid.as_str(), |v| v.name.as_str());
        let fname = match fate {
            VehicleFate::Drive => "Drive",
            VehicleFate::Tow => "Tow",
            VehicleFate::ShipOpen => "Ship Open",
            VehicleFate::ShipEnclosed => "Ship Enclosed",
            VehicleFate::SellAtOrigin => "Sell at Origin",
            VehicleFate::BuyAtDest => "Buy at Destination",
        };
        human_parts.push(format!("{vname}: {fname}"));
    }
    if let Some(svc) = service {
        human_parts.push(svc.name.clone());
    }
    human_parts.push(staging.name.clone());
    human_parts.push(route.name.clone());
    let display_label = human_parts.join(" | ");

    Ok(PlanResult {
        label: plan_label,
        display_label,
        config: VehicleConfigSummary {
            label: cfg.config_label.clone(),
            mode_label: cfg.crew_mode_label.clone(),
            road_vehicles: cfg.road.clone(),
            truck_id: cfg.truck.map(|t| t.id.clone()),
            roof_box_on: cfg.roof_box_on.clone(),
            trailer_id: cfg.trailer.as_ref().map(|(t, _, _)| t.id.clone()),
            tows: tows_summary,
            vehicle_fates: fate_map,
            flyer_count: cfg.flyer_indices.len(),
            road_people_count: cfg.road_people,
            solo_margin_flagged: cfg.solo_margin_flagged,
        },
        service_id: service.map(|s| s.id.clone()),
        service_name: service.map(|s| s.name.clone()),
        staging_id: staging.id.clone(),
        route_id: route.id.clone(),
        cost_lines: cost,
        total_usd,
        days: drive.days,
        drive_h: drive.drive_h,
        cap_h: drive.cap_h,
        arrive: arrive.format("%Y-%m-%d").to_string(),
        cargo_arrive: cargo_arrival.format("%Y-%m-%d").to_string(),
        car_note,
        staging_note: haul_note,
        flags,
        take_furniture: taken.to_vec(),
        cargo_cuft: fill.total_cuft,
        cargo_lb: fill.total_lb,
        effort,
        solo_margin_flagged: cfg.solo_margin_flagged,
    })
}

pub fn solve(scen: &MoveScenario, mode: BoundMode, keep_all: bool) -> SolveOutput {
    let mut rejected: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let configs = enumerate_configs(scen, &mut rejected);
    let n_configs = configs.len();

    let mut services: Vec<Option<&CargoServiceSpec>> = vec![None];
    for svc in &scen.market.cargo_services {
        services.push(Some(svc));
    }

    let eval_cfg = |cfg: &CandidateConfig<'_>| -> (Vec<PlanResult>, BTreeMap<String, (usize, Vec<String>)>, usize) {
        let mut local_plans = Vec::new();
        let mut local_rej: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
        let mut local_eval = 0usize;
        let pools = build_vehicle_pools(
            scen,
            &cfg.fates,
            cfg.shared_mode,
            cfg.truck,
            cfg.tows.iter().map(|t| t.gear.towed_car_cargo_cuft).sum(),
            cfg.trailer.as_ref().map(|(trl, _, p)| (*trl, *p)),
            cfg.roof_box_on.is_some(),
        );
        for &base_service in &services {
            let mut best_for_cfg: Option<PlanResult> = None;
            let mut cargo_cache: BTreeMap<&str, (Vec<String>, CargoFillResult, f64)> =
                BTreeMap::new();
            for staging in &scen.market.staging {
                let origin = staging.dispatch_origin.as_str();
                let (taken, fill, rep_usd) = cargo_cache.entry(origin).or_insert_with(|| {
                    let buys = calc_cargo_buys(
                        scen,
                        base_service,
                        origin,
                        cfg.flyer_indices.len(),
                        mode,
                    );
                    choose_furniture(scen, &pools, &buys)
                });
                if base_service.is_some() && fill.units == 0 {
                    continue;
                }
                for base_route in &scen.market.routes {
                    let route = route_for_staging(base_route, staging);
                    local_eval += 1;
                    match evaluate_candidate(
                        scen,
                        cfg,
                        base_service,
                        staging,
                        &route,
                        taken,
                        fill,
                        *rep_usd,
                        mode,
                    ) {
                        Ok(plan) => {
                            if keep_all {
                                local_plans.push(plan);
                            } else if best_for_cfg
                                .as_ref()
                                .is_none_or(|b| plan.total_usd < b.total_usd)
                            {
                                best_for_cfg = Some(plan);
                            }
                        }
                        Err(reasons) => {
                            let label_hint = format!(
                                "{} | {} | {}",
                                cfg.config_label, staging.id, route.id
                            );
                            for r in reasons {
                                push_rejection(&mut local_rej, &r, &label_hint);
                            }
                        }
                    }
                }
            }
            if let Some(best) = best_for_cfg {
                local_plans.push(best);
            }
        }
        (local_plans, local_rej, local_eval)
    };

    #[cfg(not(target_arch = "wasm32"))]
    let partials: Vec<_> = configs.par_iter().map(eval_cfg).collect();
    #[cfg(target_arch = "wasm32")]
    let partials: Vec<_> = configs.iter().map(eval_cfg).collect();

    let mut plans = Vec::new();
    let mut n_eval = 0usize;
    for (p, r_map, evals) in partials {
        n_eval += evals;
        plans.extend(p);
        for (reason, (cnt, exs)) in r_map {
            let entry = rejected.entry(reason).or_insert_with(|| (0, Vec::new()));
            entry.0 += cnt;
            for e in exs {
                if entry.1.len() < 3 {
                    entry.1.push(e);
                }
            }
        }
    }

    plans.sort_by(|a, b| a.total_usd.total_cmp(&b.total_usd));
    let mut rejected_vec: Vec<RejectionEntry> = rejected
        .into_iter()
        .map(|(reason, (count, examples))| RejectionEntry {
            reason,
            count,
            examples,
        })
        .collect();
    rejected_vec.sort_by(|a, b| b.count.cmp(&a.count));

    let n_feasible = plans.len();
    SolveOutput {
        plans,
        rejected: rejected_vec,
        n_configs,
        n_eval,
        n_feasible,
    }
}

pub fn pick_winner(scen: &MoveScenario, base_out: &SolveOutput) -> WinnerSelection {
    let hi_plans = solve(scen, BoundMode::Pessimistic, true).plans;
    let lo_plans = solve(scen, BoundMode::Optimistic, false).plans;
    let plans = &base_out.plans;
    let best = plans.first().cloned();
    let best_non_solo = plans.iter().find(|p| !p.solo_margin_flagged).cloned();

    let req_usd = scen
        .travelers
        .iter()
        .filter(|t| t.require_solo_margin)
        .map(|t| t.min_savings_usd)
        .fold(0.0_f64, f64::max);
    let req_frac = scen
        .travelers
        .iter()
        .filter(|t| t.require_solo_margin)
        .map(|t| t.min_savings_frac)
        .fold(0.0_f64, f64::max);

    let (mut winner, solo_best, solo_saving_usd, mut solo_strong) = match (&best, &best_non_solo) {
        (Some(b), Some(non)) if b.solo_margin_flagged => {
            let saving = non.total_usd - b.total_usd;
            let frac = saving / non.total_usd.abs().max(1.0);
            let strong = saving >= req_usd && frac >= req_frac && {
                let hi_same = hi_plans.iter().find(|p| p.label == b.label);
                let hi_non = hi_plans.iter().find(|p| !p.solo_margin_flagged);
                match (hi_same, hi_non) {
                    (Some(s), Some(n)) => {
                        let hs = n.total_usd - s.total_usd;
                        hs >= req_usd && hs / n.total_usd.abs().max(1.0) >= req_frac
                    }
                    _ => false,
                }
            };
            let chosen = if strong { b.clone() } else { non.clone() };
            (Some(chosen), Some(b.clone()), saving, strong)
        }
        _ => (best.clone(), None, 0.0, false),
    };
    if winner.is_none() {
        winner = best;
        solo_strong = false;
    }

    let range_lo_usd = lo_plans.first().map_or(0.0, |p| p.total_usd);
    let range_hi_usd = hi_plans.first().map_or(0.0, |p| p.total_usd);

    WinnerSelection {
        winner,
        solo_best,
        solo_saving_usd,
        solo_strong,
        range_lo_usd,
        range_hi_usd,
    }
}

pub fn run_sensitivity(scen: &MoveScenario) -> Vec<SensitivityRow> {
    let base_out = solve(scen, BoundMode::Expected, false);
    let base_win = pick_winner(scen, &base_out).winner;
    let base_label = base_win.as_ref().map(|w| w.label.as_str()).unwrap_or("");
    let base_total = base_win.as_ref().map_or(0.0, |w| w.total_usd);

    let mut cases: Vec<(&str, Box<dyn Fn(&mut MoveScenario) + Sync>)> = vec![
        ("Fuel prices -20%", Box::new(|s| {
            for (_, row) in s.market.fuel_usd_per_gal.iter_mut() {
                *row = row.scale(0.8);
            }
        })),
        ("Fuel prices +30%", Box::new(|s| {
            for (_, row) in s.market.fuel_usd_per_gal.iter_mut() {
                *row = row.scale(1.3);
            }
        })),
        ("Cargo inventory x0.75", Box::new(|s| {
            for it in &mut s.inventory {
                if it.decision == crate::model::ItemDecision::Take {
                    it.cuft_each *= 0.75;
                    it.lb_each *= 0.75;
                }
            }
        })),
        ("Cargo inventory x1.25", Box::new(|s| {
            for it in &mut s.inventory {
                if it.decision == crate::model::ItemDecision::Take {
                    it.cuft_each *= 1.25;
                    it.lb_each *= 1.25;
                }
            }
        })),
        ("Truck quotes +40%", Box::new(|s| {
            for t in &mut s.market.trucks {
                t.price_usd = t.price_usd.scale(1.4);
                for val in t.price_by_origin.values_mut() {
                    *val = val.scale(1.4);
                }
            }
        })),
        ("Car shipping +40%", Box::new(|s| {
            s.market.car_ship.open_usd = s.market.car_ship.open_usd.scale(1.4);
            s.market.car_ship.enclosed_usd = s.market.car_ship.enclosed_usd.scale(1.4);
        })),
        ("Car shipping -30%", Box::new(|s| {
            s.market.car_ship.open_usd = s.market.car_ship.open_usd.scale(0.7);
            s.market.car_ship.enclosed_usd = s.market.car_ship.enclosed_usd.scale(0.7);
        })),
        ("Containers -30%", Box::new(|s| {
            for svc in &mut s.market.cargo_services {
                svc.unit_usd = svc.unit_usd.scale(0.7);
                svc.fixed_usd = svc.fixed_usd.scale(0.7);
                for val in svc.price_by_origin.values_mut() {
                    *val = val.scale(0.7);
                }
            }
        })),
        ("Furniture never sells (p=0)", Box::new(|s| {
            for it in &mut s.inventory {
                if it.decision == crate::model::ItemDecision::Optimize {
                    it.p_sell = 0.0;
                }
            }
        })),
        ("Furniture always sells (p=1)", Box::new(|s| {
            for it in &mut s.inventory {
                if it.decision == crate::model::ItemDecision::Optimize {
                    it.p_sell = 1.0;
                }
            }
        })),
        ("Snow risk x2", Box::new(|s| {
            for r in &mut s.market.routes {
                r.snow_delay_p = (r.snow_delay_p * 2.0).min(1.0);
                r.snow_drive_p = (r.snow_drive_p * 2.0).min(1.0);
                r.chain_p_tow = (r.chain_p_tow * 2.0).min(1.0);
                r.chain_p_awd = (r.chain_p_awd * 2.0).min(1.0);
            }
        })),
    ];

    if scen.vehicles.iter().any(|v| v.allowed_fates.contains(&VehicleFate::SellAtOrigin)) {
        cases.push(("Origin car resale -35%", Box::new(|s| {
            for v in &mut s.vehicles {
                v.origin_sale_usd = v.origin_sale_usd.scale(0.65);
                v.dest_sale_usd = v.dest_sale_usd.scale(0.65);
            }
        })));
    }

    let eval_case = |(name, mutate): &(&str, Box<dyn Fn(&mut MoveScenario) + Sync>)| -> SensitivityRow {
        let mut trial = scen.clone();
        mutate(&mut trial);
        let out = solve(&trial, BoundMode::Expected, false);
        let win = pick_winner(&trial, &out).winner;
        let w_label = win.as_ref().map(|w| w.label.clone());
        let total = win.as_ref().map(|w| w.total_usd);
        let delta_usd = total.map_or(0.0, |t| t - base_total);
        let changed = w_label.as_deref().is_some_and(|l| l != base_label);
        SensitivityRow {
            case_name: (*name).to_string(),
            winner_label: w_label,
            total_usd: total,
            delta_usd,
            changed,
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    return cases.par_iter().map(eval_case).collect();
    #[cfg(target_arch = "wasm32")]
    return cases.iter().map(eval_case).collect();
}
