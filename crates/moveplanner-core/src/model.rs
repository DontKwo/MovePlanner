use std::collections::BTreeMap;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("Invalid YAML/JSON scenario: {0}")]
    Parse(String),
    #[error("Invalid CSV inventory row: {0}")]
    Csv(String),
    #[error("Validation error: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundMode {
    Expected,
    Optimistic,
    Pessimistic,
}

impl BoundMode {
    pub fn from_str_opt(s: &str) -> Result<Self, ModelError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "v" | "expected" | "mid" => Ok(Self::Expected),
            "lo" | "optimistic" => Ok(Self::Optimistic),
            "hi" | "pessimistic" => Ok(Self::Pessimistic),
            other => Err(ModelError::Validation(format!("Unknown range bound '{other}'"))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum RangeValue {
    Scalar(f64),
    Band { v: f64, lo: f64, hi: f64 },
}

impl RangeValue {
    pub fn resolve(&self, mode: BoundMode) -> f64 {
        match self {
            Self::Scalar(v) => *v,
            Self::Band { v, lo, hi } => match mode {
                BoundMode::Expected => *v,
                BoundMode::Optimistic => *lo,
                BoundMode::Pessimistic => *hi,
            },
        }
    }

    pub fn scale(&self, factor: f64) -> Self {
        match self {
            Self::Scalar(v) => Self::Scalar(*v * factor),
            Self::Band { v, lo, hi } => Self::Band {
                v: *v * factor,
                lo: *lo * factor,
                hi: *hi * factor,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum RangeFuelRow {
    Row([f64; 3]),
    Band { v: [f64; 3], lo: [f64; 3], hi: [f64; 3] },
}

impl RangeFuelRow {
    pub fn resolve(&self, mode: BoundMode) -> [f64; 3] {
        match self {
            Self::Row(r) => *r,
            Self::Band { v, lo, hi } => match mode {
                BoundMode::Expected => *v,
                BoundMode::Optimistic => *lo,
                BoundMode::Pessimistic => *hi,
            },
        }
    }

    pub fn scale(&self, factor: f64) -> Self {
        let s3 = |r: [f64; 3]| [r[0] * factor, r[1] * factor, r[2] * factor];
        match self {
            Self::Row(r) => Self::Row(s3(*r)),
            Self::Band { v, lo, hi } => Self::Band {
                v: s3(*v),
                lo: s3(*lo),
                hi: s3(*hi),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DatesConfig {
    pub earliest_departure: String,
    pub latest_arrival: String,
    pub max_trip_days: i64,
    pub cargo_deadline: String,
    #[serde(default = "default_grace_days")]
    pub second_car_grace_days: i64,
    #[serde(default)]
    pub holidays: Vec<String>,
}

fn default_grace_days() -> i64 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TravelerSpec {
    pub id: String,
    pub name: String,
    pub max_drive_h_per_day: f64,
    pub max_solo_drive_h_per_day: f64,
    #[serde(default = "default_true")]
    pub can_drive_truck: bool,
    #[serde(default)]
    pub age_under_25: bool,
    #[serde(default)]
    pub solo_driving_penalty_usd: f64,
    #[serde(default)]
    pub require_solo_margin: bool,
    #[serde(default)]
    pub min_savings_usd: f64,
    #[serde(default)]
    pub min_savings_frac: f64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TripConfig {
    pub buffer_days_required: i64,
    pub moving_speed_car_mph: f64,
    pub moving_speed_towing_mph: f64,
    pub moving_speed_truck_mph: f64,
    pub stop_overhead_frac: f64,
    pub food_incremental_usd_per_person_day: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CargoConfig {
    pub inventory_margin_frac: f64,
    pub packing_efficiency: f64,
    pub packing_supplies_usd: f64,
    pub ship_lead_days: i64,
    #[serde(default = "default_bulky_cuft")]
    pub bulky_threshold_cuft: f64,
    #[serde(default = "default_car_cargo_lb")]
    pub default_car_cargo_lb: f64,
}

fn default_bulky_cuft() -> f64 {
    20.0
}

fn default_car_cargo_lb() -> f64 {
    700.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FurnitureConfig {
    pub dest_sales_tax_frac: f64,
    #[serde(default)]
    pub replace_hassle_usd_per_row: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RiskConfig {
    pub snow_aversion_usd: f64,
    pub chain_aversion_usd: f64,
    pub high_mile_aversion_usd: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum FuelKind {
    Regular,
    Premium,
    Diesel,
}

impl FuelKind {
    pub fn column_index(self) -> usize {
        match self {
            Self::Regular => 0,
            Self::Premium => 1,
            Self::Diesel => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum VehicleFate {
    Drive,
    Tow,
    ShipOpen,
    ShipEnclosed,
    SellAtOrigin,
    BuyAtDest,
}

impl VehicleFate {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drive => "drive",
            Self::Tow => "tow",
            Self::ShipOpen => "ship_open",
            Self::ShipEnclosed => "ship_enclosed",
            Self::SellAtOrigin => "sell_at_origin",
            Self::BuyAtDest => "buy_at_dest",
        }
    }

    pub fn is_shipped(self) -> bool {
        matches!(self, Self::ShipOpen | Self::ShipEnclosed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReplacementPurchaseSpec {
    pub price_usd: f64,
    pub origin_discount_frac: f64,
    pub origin_tax_frac: f64,
    pub dest_tax_frac: f64,
    pub dest_use_tax_credit: bool,
    pub origin_extra_fees_usd: f64,
    #[serde(default)]
    pub depends_on_selling_vehicle: Option<String>,
    #[serde(default = "default_two")]
    pub effort_points: f64,
}

fn default_two() -> f64 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VehicleSpec {
    pub id: String,
    pub name: String,
    pub fuel: FuelKind,
    pub mpg_hwy: f64,
    pub mpg_towing_light: f64,
    pub mpg_towing_heavy: f64,
    pub cargo_cuft_solo: f64,
    pub cargo_cuft_shared: f64,
    #[serde(default = "default_car_cargo_lb")]
    pub cargo_lb: f64,
    pub curb_lb: f64,
    pub tow_rating_lb: f64,
    pub tongue_limit_lb: f64,
    #[serde(default)]
    pub has_hitch: bool,
    #[serde(default)]
    pub hitch_install_usd: f64,
    #[serde(default)]
    pub chain_fwd_avg: bool,
    pub allowed_fates: Vec<VehicleFate>,
    #[serde(default)]
    pub condition_risk_trip: f64,
    #[serde(default)]
    pub breakdown_cost_usd: f64,
    #[serde(default = "default_zero_range")]
    pub origin_sale_usd: RangeValue,
    #[serde(default = "default_zero_range")]
    pub dest_sale_usd: RangeValue,
    #[serde(default)]
    pub dest_registration_usd: f64,
    #[serde(default)]
    pub replacement: Option<ReplacementPurchaseSpec>,
}

fn default_zero_range() -> RangeValue {
    RangeValue::Scalar(0.0)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FlightMarket {
    pub fare_usd: RangeValue,
    pub dest_ground_usd: f64,
    pub travel_day_food_usd: f64,
    pub bag_fees_usd: Vec<f64>,
    pub bag_cuft: f64,
    pub bag_lb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HotelMarket {
    pub per_night_usd: RangeValue,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RideshareMarket {
    pub no_car_usd_per_day: f64,
    pub one_car_usd_per_day: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChainsMarket {
    pub truck_usd: f64,
    pub towing_extra_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoofBoxMarket {
    pub cuft: f64,
    pub max_cargo_lb: f64,
    pub net_usd: RangeValue,
    pub mpg_penalty_frac: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteSegment {
    pub region: String,
    pub miles: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RouteSpec {
    pub id: String,
    pub name: String,
    pub family: String,
    pub miles: f64,
    #[serde(default)]
    pub tolls_usd: f64,
    #[serde(default)]
    pub hassle_usd: f64,
    #[serde(default)]
    pub snow_delay_p: f64,
    #[serde(default)]
    pub snow_drive_p: f64,
    #[serde(default)]
    pub chain_p_tow: f64,
    #[serde(default)]
    pub chain_p_awd: f64,
    #[serde(default)]
    pub mi_above_5000ft: f64,
    pub segments: Vec<RouteSegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StagingSpec {
    pub id: String,
    pub name: String,
    pub location: String,
    pub dispatch_origin: String,
    #[serde(default)]
    pub truck_only: bool,
    #[serde(default)]
    pub extra_truck_miles: f64,
    #[serde(default)]
    pub extra_days: i64,
    #[serde(default)]
    pub permission_risk: f64,
    #[serde(default)]
    pub refusal_fallback_usd: f64,
    #[serde(default)]
    pub route_delta_mi: BTreeMap<String, f64>,
    #[serde(default)]
    pub extra_cost_usd: f64,
    #[serde(default)]
    pub flight_delta_usd: f64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StagingHaulMarket {
    pub car_load_cuft: f64,
    pub extra_run_hassle_usd: f64,
    pub local_truck_usd: f64,
    pub local_truck_mpg: f64,
    pub local_truck_mile_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TruckSpec {
    pub id: String,
    pub name: String,
    pub company: String,
    pub cuft: f64,
    pub payload_lb: f64,
    pub mpg: f64,
    pub mpg_towing: f64,
    pub fuel: FuelKind,
    pub price_usd: RangeValue,
    #[serde(default)]
    pub price_by_origin: BTreeMap<String, RangeValue>,
    pub tax_frac: f64,
    pub included_miles: f64,
    #[serde(default)]
    pub included_mi_by_origin: BTreeMap<String, f64>,
    pub extra_mile_usd: f64,
    pub fees_usd: f64,
    pub damage_cover_usd: f64,
    #[serde(default = "default_min_age")]
    pub min_age: u32,
    #[serde(default)]
    pub age_fee_usd: f64,
    #[serde(default)]
    pub age_flag: String,
    #[serde(default)]
    pub can_tow: bool,
    #[serde(default = "default_truck_tow_limit")]
    pub tow_limit_lb: f64,
    #[serde(default)]
    pub tow_flag: String,
}

fn default_min_age() -> u32 {
    18
}

fn default_truck_tow_limit() -> f64 {
    10000.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TowGearSpec {
    pub id: String,
    pub name: String,
    pub company: String,
    pub max_car_lb: f64,
    pub empty_lb: f64,
    pub price_usd: RangeValue,
    #[serde(default)]
    pub price_by_origin: BTreeMap<String, RangeValue>,
    pub tax_frac: f64,
    #[serde(default)]
    pub truck_required: bool,
    #[serde(default)]
    pub tower_curb_exceeds_load: bool,
    #[serde(default)]
    pub towed_car_cargo_cuft: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrailerSpec {
    pub id: String,
    pub name: String,
    pub company: String,
    pub cuft: f64,
    pub payload_lb: f64,
    pub empty_lb: f64,
    pub tongue_frac: f64,
    pub price_usd: RangeValue,
    #[serde(default)]
    pub price_by_origin: BTreeMap<String, RangeValue>,
    pub tax_frac: f64,
    #[serde(default)]
    pub flag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SmallServiceSpec {
    pub id: String,
    pub name: String,
    pub unit_usd: RangeValue,
    pub unit_cuft: f64,
    pub unit_lb: f64,
    pub transit_business_days: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CargoServiceSpec {
    pub id: String,
    pub name: String,
    pub unit_cuft: f64,
    pub unit_lb: f64,
    pub unit_usd: RangeValue,
    pub fixed_usd: RangeValue,
    #[serde(default = "default_one_u32")]
    pub min_units: usize,
    #[serde(default = "default_three_usize")]
    pub max_units: usize,
    pub transit_business_days: f64,
    #[serde(default)]
    pub price_by_origin: BTreeMap<String, RangeValue>,
    #[serde(default = "default_true")]
    pub rigid: bool,
    #[serde(default = "default_true")]
    pub bulky_ok: bool,
    #[serde(default = "default_two")]
    pub effort_points: f64,
    #[serde(default)]
    pub dest_refusal_p: f64,
    #[serde(default)]
    pub dest_fallback_usd: f64,
    #[serde(default)]
    pub flag: String,
}

fn default_one_u32() -> usize {
    1
}

fn default_three_usize() -> usize {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CarShipMarket {
    pub open_usd: RangeValue,
    pub enclosed_usd: RangeValue,
    pub second_car_discount_usd: f64,
    #[serde(default = "default_three_i64")]
    pub ship_lead_days: i64,
    pub pickup_window_days: i64,
    pub transit_days: i64,
    pub items_cuft: f64,
    pub items_lb: f64,
}

fn default_three_i64() -> i64 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MarketConfig {
    pub default_fuel_region: String,
    #[serde(default)]
    pub shuttle_vehicle_id: Option<String>,
    pub fuel_usd_per_gal: IndexMap<String, RangeFuelRow>,
    pub flight: FlightMarket,
    pub hotel: HotelMarket,
    pub rideshare: RideshareMarket,
    pub chains: ChainsMarket,
    pub roof_box: RoofBoxMarket,
    #[serde(default)]
    pub distances_mi: BTreeMap<String, f64>,
    pub routes: Vec<RouteSpec>,
    pub staging: Vec<StagingSpec>,
    pub staging_haul: StagingHaulMarket,
    #[serde(default)]
    pub trucks: Vec<TruckSpec>,
    #[serde(default)]
    pub tow_gear: Vec<TowGearSpec>,
    #[serde(default)]
    pub trailers: Vec<TrailerSpec>,
    pub small_services: Vec<SmallServiceSpec>,
    #[serde(default)]
    pub cargo_services: Vec<CargoServiceSpec>,
    pub car_ship: CarShipMarket,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ItemDecision {
    Take,
    Optimize,
    Leave,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryItem {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub qty: f64,
    pub cuft_each: f64,
    pub lb_each: f64,
    #[serde(default)]
    pub essential: bool,
    #[serde(default)]
    pub fragile: bool,
    pub decision: ItemDecision,
    pub location: String,
    #[serde(default)]
    pub replace_new_usd: f64,
    #[serde(default)]
    pub replace_used_usd: f64,
    #[serde(default)]
    pub resale_usd: f64,
    #[serde(default)]
    pub p_sell: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MoveScenario {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub dates: DatesConfig,
    pub travelers: Vec<TravelerSpec>,
    pub trip: TripConfig,
    pub cargo: CargoConfig,
    pub furniture: FurnitureConfig,
    pub risk: RiskConfig,
    pub vehicles: Vec<VehicleSpec>,
    pub market: MarketConfig,
    pub inventory: Vec<InventoryItem>,
}

impl MoveScenario {
    pub fn from_yaml(yaml_text: &str) -> Result<Self, ModelError> {
        let scen: Self = serde_yaml_ng::from_str(yaml_text)
            .map_err(|e| ModelError::Parse(e.to_string()))?;
        scen.validate()?;
        Ok(scen)
    }

    pub fn to_yaml(&self) -> Result<String, ModelError> {
        serde_yaml_ng::to_string(self).map_err(|e| ModelError::Parse(e.to_string()))
    }

    pub fn validate(&self) -> Result<(), ModelError> {
        if self.travelers.is_empty() {
            return Err(ModelError::Validation("At least one traveler is required".into()));
        }
        if self.market.routes.is_empty() {
            return Err(ModelError::Validation("At least one route is required".into()));
        }
        if self.market.staging.is_empty() {
            return Err(ModelError::Validation("At least one staging option is required".into()));
        }
        if self.market.small_services.is_empty() {
            return Err(ModelError::Validation("At least one small parcel service is required".into()));
        }
        if !self.market.fuel_usd_per_gal.contains_key(&self.market.default_fuel_region) {
            return Err(ModelError::Validation(format!(
                "Default fuel region '{}' missing from fuel table",
                self.market.default_fuel_region
            )));
        }
        Ok(())
    }

    pub fn parse_inventory_csv(csv_text: &str) -> Result<Vec<InventoryItem>, ModelError> {
        let mut rdr = csv::Reader::from_reader(csv_text.as_bytes());
        let mut items = Vec::new();
        for rec in rdr.deserialize() {
            let item: InventoryItem = rec.map_err(|e| ModelError::Csv(e.to_string()))?;
            items.push(item);
        }
        Ok(items)
    }
}
