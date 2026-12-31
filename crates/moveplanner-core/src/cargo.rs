use serde::{Deserialize, Serialize};

use crate::model::{
    BoundMode, CargoServiceSpec, InventoryItem, ItemDecision, MoveScenario, VehicleFate, VehicleSpec,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CargoPool {
    pub name: String,
    pub cuft: f64,
    pub lb: f64,
    pub bulky_ok: bool,
    pub with_people: bool,
    pub rigid: bool,
}

#[derive(Debug, Clone)]
pub struct CargoBuys<'a> {
    pub service: Option<&'a CargoServiceSpec>,
    pub service_unit_usd: f64,
    pub service_fixed_usd: f64,
    pub bag_fees: Vec<f64>,
    pub bag_cuft: f64,
    pub bag_lb: f64,
    pub box_usd: f64,
    pub box_cuft: f64,
    pub box_lb: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemVolumeSummary {
    pub bulky_cuft: f64,
    pub bulky_lb: f64,
    pub ess_cuft: f64,
    pub ess_lb: f64,
    pub frag_cuft: f64,
    pub frag_lb: f64,
    pub loose_cuft: f64,
    pub loose_lb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CargoFillResult {
    pub ok: bool,
    pub reason: Option<String>,
    pub cost_usd: f64,
    pub units: usize,
    pub bags: usize,
    pub boxes: usize,
    pub total_cuft: f64,
    pub total_lb: f64,
    pub bulky_cuft: f64,
    pub essential_cuft: f64,
    pub essential_overflow_cuft: f64,
    pub fragile_in_freight_cuft: f64,
}

pub fn effective_cuft(cuft: f64, lb_cap: f64, density_lb_per_cuft: f64) -> f64 {
    if density_lb_per_cuft <= 0.0 {
        return cuft;
    }
    cuft.min(lb_cap / density_lb_per_cuft)
}

pub fn calc_item_volume(items: &[&InventoryItem], bulky_threshold_cuft: f64) -> ItemVolumeSummary {
    let mut vol = ItemVolumeSummary::default();
    for it in items {
        let cuft = it.qty * it.cuft_each;
        let lb = it.qty * it.lb_each;
        if it.cuft_each > bulky_threshold_cuft {
            vol.bulky_cuft += cuft;
            vol.bulky_lb += lb;
        } else if it.essential {
            vol.ess_cuft += cuft;
            vol.ess_lb += lb;
        } else if it.fragile {
            vol.frag_cuft += cuft;
            vol.frag_lb += lb;
        } else {
            vol.loose_cuft += cuft;
            vol.loose_lb += lb;
        }
    }
    vol
}

pub fn calc_small_parcel_cost(
    mut rem_cuft: f64,
    density: f64,
    buys: &CargoBuys<'_>,
) -> Option<(f64, usize, usize)> {
    let mut cost = 0.0;
    let mut bag_count = 0usize;
    let bag_cap = effective_cuft(buys.bag_cuft, buys.bag_lb, density);
    for &fee in &buys.bag_fees {
        if rem_cuft <= 1e-9 {
            break;
        }
        let box_cost_same_space = if buys.box_usd > 0.0 && buys.box_cuft > 0.0 {
            (bag_cap / buys.box_cuft).ceil() * buys.box_usd
        } else {
            1e12
        };
        if fee > box_cost_same_space {
            break;
        }
        rem_cuft = (rem_cuft - bag_cap).max(0.0);
        cost += fee;
        bag_count += 1;
    }
    let mut boxes = 0usize;
    if rem_cuft > 1e-9 {
        if buys.box_usd <= 0.0 {
            return None;
        }
        let box_cap = effective_cuft(buys.box_cuft, buys.box_lb, density);
        if box_cap <= 0.0 {
            return None;
        }
        boxes = (rem_cuft / box_cap).ceil() as usize;
        cost += (boxes as f64) * buys.box_usd;
    }
    Some((cost, bag_count, boxes))
}

pub fn fill_cargo(
    items: &[&InventoryItem],
    pools: &[CargoPool],
    buys: &CargoBuys<'_>,
    margin_frac: f64,
    packing_eff: f64,
    bulky_threshold_cuft: f64,
) -> CargoFillResult {
    let vol = calc_item_volume(items, bulky_threshold_cuft);
    let scale = 1.0 + margin_frac;
    let bulky = vol.bulky_cuft * scale;
    let ess = vol.ess_cuft * scale;
    let frag = vol.frag_cuft * scale;
    let loose = vol.loose_cuft * scale;
    let total_cuft = bulky + ess + frag + loose;
    let total_lb = (vol.bulky_lb + vol.ess_lb + vol.frag_lb + vol.loose_lb) * scale;
    let density = if total_cuft > 0.0 {
        total_lb / total_cuft
    } else {
        0.0
    };

    let mut free_bulky = 0.0;
    let mut free_people = 0.0;
    let mut free_other = 0.0;
    for pool in pools {
        let base_cuft = pool.cuft * if pool.rigid { packing_eff } else { 1.0 };
        let cap = effective_cuft(base_cuft, pool.lb, density);
        if pool.bulky_ok {
            free_bulky += cap;
        } else if pool.with_people {
            free_people += cap;
        } else {
            free_other += cap;
        }
    }

    let bulky_left = (bulky - free_bulky).max(0.0);
    let people_room = free_people + (free_bulky - bulky).max(0.0);
    let ess_over = (ess - people_room).max(0.0);
    let frag_room = (people_room - ess).max(0.0);
    let frag_over = (frag - frag_room).max(0.0);
    let spare = (frag_room - frag).max(0.0) + free_other;
    let loose_left = (loose + frag_over - spare).max(0.0);

    let (min_units, max_units) = match buys.service {
        Some(svc) => (svc.min_units, svc.max_units),
        None => (0, 0),
    };
    let mut best: Option<(f64, usize, usize, usize)> = None;
    let mut unit_counts = vec![0usize];
    if max_units >= min_units && buys.service.is_some() {
        for n in min_units..=max_units {
            if n > 0 {
                unit_counts.push(n);
            }
        }
    }

    for n_units in unit_counts {
        let mut svc_cap = 0.0;
        let mut cost = 0.0;
        if n_units > 0 {
            if let Some(svc) = buys.service {
                let unit_cuft = svc.unit_cuft * if svc.rigid { packing_eff } else { 1.0 };
                svc_cap = (n_units as f64) * effective_cuft(unit_cuft, svc.unit_lb, density);
                cost = buys.service_fixed_usd + (n_units as f64) * buys.service_unit_usd;
            }
        }
        let bulky_room = match buys.service {
            Some(svc) if svc.bulky_ok => svc_cap,
            _ => 0.0,
        };
        if bulky_left > bulky_room + 1e-9 {
            continue;
        }
        let rem = ess_over + (loose_left - (svc_cap - bulky_left)).max(0.0);
        let Some((parcel_cost, bags, boxes)) = calc_small_parcel_cost(rem, density, buys) else {
            continue;
        };
        cost += parcel_cost;
        if best.is_none_or(|(b_cost, _, _, _)| cost < b_cost) {
            best = Some((cost, n_units, bags, boxes));
        }
    }

    match best {
        None => CargoFillResult {
            ok: false,
            reason: Some("bulky items do not fit any chosen carrier".into()),
            cost_usd: 0.0,
            units: 0,
            bags: 0,
            boxes: 0,
            total_cuft,
            total_lb,
            bulky_cuft: bulky,
            essential_cuft: ess,
            essential_overflow_cuft: ess_over,
            fragile_in_freight_cuft: frag_over,
        },
        Some((cost_usd, units, bags, boxes)) => CargoFillResult {
            ok: true,
            reason: None,
            cost_usd,
            units,
            bags,
            boxes,
            total_cuft,
            total_lb,
            bulky_cuft: bulky,
            essential_cuft: ess,
            essential_overflow_cuft: ess_over,
            fragile_in_freight_cuft: frag_over,
        },
    }
}

pub fn calc_furniture_net_replace(
    it: &InventoryItem,
    dest_tax_frac: f64,
    hassle_usd: f64,
) -> f64 {
    let new_usd = it.replace_new_usd * (1.0 + dest_tax_frac);
    let replace = if it.replace_used_usd > 0.0 {
        new_usd.min(it.replace_used_usd)
    } else {
        new_usd
    };
    let proceeds = it.p_sell * it.resale_usd;
    it.qty * (replace - proceeds) + hassle_usd
}

pub fn calc_cargo_buys<'a>(
    scen: &'a MoveScenario,
    service: Option<&'a CargoServiceSpec>,
    dispatch_origin: &str,
    flyer_count: usize,
    mode: BoundMode,
) -> CargoBuys<'a> {
    let mut bag_fees = Vec::new();
    for _ in 0..flyer_count {
        bag_fees.extend_from_slice(&scen.market.flight.bag_fees_usd);
    }
    bag_fees.sort_by(|a, b| a.total_cmp(b));
    let small = &scen.market.small_services[0];
    let (svc_unit_usd, svc_fixed_usd) = match service {
        Some(svc) => {
            let unit = svc
                .price_by_origin
                .get(dispatch_origin)
                .unwrap_or(&svc.unit_usd)
                .resolve(mode);
            let fixed = svc.fixed_usd.resolve(mode);
            (unit, fixed)
        }
        None => (0.0, 0.0),
    };
    CargoBuys {
        service,
        service_unit_usd: svc_unit_usd,
        service_fixed_usd: svc_fixed_usd,
        bag_fees,
        bag_cuft: scen.market.flight.bag_cuft,
        bag_lb: scen.market.flight.bag_lb,
        box_usd: small.unit_usd.resolve(mode),
        box_cuft: small.unit_cuft,
        box_lb: small.unit_lb,
    }
}

pub fn choose_furniture(
    scen: &MoveScenario,
    pools: &[CargoPool],
    buys: &CargoBuys<'_>,
) -> (Vec<String>, CargoFillResult, f64) {
    let margin = scen.cargo.inventory_margin_frac;
    let eff = scen.cargo.packing_efficiency;
    let bulky_thresh = scen.cargo.bulky_threshold_cuft;
    let base_items: Vec<&InventoryItem> = scen
        .inventory
        .iter()
        .filter(|it| it.decision == ItemDecision::Take)
        .collect();
    let mut taken_ids: Vec<String> = Vec::new();
    let mut fill = fill_cargo(&base_items, pools, buys, margin, eff, bulky_thresh);
    let mut replace_usd = 0.0;

    let mut optional: Vec<&InventoryItem> = scen
        .inventory
        .iter()
        .filter(|it| it.decision == ItemDecision::Optimize)
        .collect();
    let tax = scen.furniture.dest_sales_tax_frac;
    let hassle = scen.furniture.replace_hassle_usd_per_row;
    optional.sort_by(|a, b| {
        let na = calc_furniture_net_replace(a, tax, hassle);
        let nb = calc_furniture_net_replace(b, tax, hassle);
        nb.total_cmp(&na)
    });

    for opt_item in optional {
        let mut trial_items = base_items.clone();
        for tid in &taken_ids {
            if let Some(found) = scen.inventory.iter().find(|i| &i.id == tid) {
                trial_items.push(found);
            }
        }
        trial_items.push(opt_item);
        let trial = fill_cargo(&trial_items, pools, buys, margin, eff, bulky_thresh);
        let net = calc_furniture_net_replace(opt_item, tax, hassle);
        if (fill.ok && trial.ok && trial.cost_usd - fill.cost_usd < net)
            || (!fill.ok && trial.ok)
        {
            taken_ids.push(opt_item.id.clone());
            fill = trial;
        } else {
            replace_usd += net;
        }
    }
    taken_ids.sort();
    (taken_ids, fill, replace_usd)
}

pub fn build_vehicle_pools(
    scen: &MoveScenario,
    fates: &[(String, VehicleFate)],
    shared_mode: bool,
    truck_opt: Option<&crate::model::TruckSpec>,
    towed_extra_cuft: f64,
    trailer_opt: Option<(&crate::model::TrailerSpec, f64)>,
    has_roof_box: bool,
) -> Vec<CargoPool> {
    let mut pools = Vec::new();
    let mut veh_map: std::collections::BTreeMap<&str, &VehicleSpec> =
        std::collections::BTreeMap::new();
    for v in &scen.vehicles {
        veh_map.insert(v.id.as_str(), v);
    }

    if let Some(trk) = truck_opt {
        pools.push(CargoPool {
            name: "truck".into(),
            cuft: trk.cuft,
            lb: trk.payload_lb,
            bulky_ok: true,
            with_people: true,
            rigid: true,
        });
    }
    for (vid, fate) in fates {
        if *fate == VehicleFate::Drive {
            if let Some(v) = veh_map.get(vid.as_str()) {
                let cuft = if shared_mode {
                    v.cargo_cuft_shared
                } else {
                    v.cargo_cuft_solo
                };
                pools.push(CargoPool {
                    name: vid.clone(),
                    cuft,
                    lb: if v.cargo_lb > 0.0 {
                        v.cargo_lb
                    } else {
                        scen.cargo.default_car_cargo_lb
                    },
                    bulky_ok: false,
                    with_people: true,
                    rigid: false,
                });
            }
        }
    }
    if towed_extra_cuft > 0.0 {
        pools.push(CargoPool {
            name: "towed cargo".into(),
            cuft: towed_extra_cuft,
            lb: 300.0,
            bulky_ok: false,
            with_people: true,
            rigid: false,
        });
    }
    if let Some((trl, payload_lb)) = trailer_opt {
        pools.push(CargoPool {
            name: trl.id.clone(),
            cuft: trl.cuft,
            lb: payload_lb,
            bulky_ok: true,
            with_people: true,
            rigid: true,
        });
    }
    if has_roof_box {
        pools.push(CargoPool {
            name: "roof box".into(),
            cuft: scen.market.roof_box.cuft,
            lb: scen.market.roof_box.max_cargo_lb,
            bulky_ok: false,
            with_people: true,
            rigid: false,
        });
    }
    for (vid, fate) in fates {
        if fate.is_shipped() {
            pools.push(CargoPool {
                name: format!("{vid} (shipped)"),
                cuft: scen.market.car_ship.items_cuft,
                lb: scen.market.car_ship.items_lb,
                bulky_ok: false,
                with_people: false,
                rigid: false,
            });
        }
    }
    pools
}
