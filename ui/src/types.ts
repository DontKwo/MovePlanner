export type RangeValue = number | { v: number; lo: number; hi: number };

export interface PresetSummary {
  id: string;
  name: string;
  description: string;
  yaml: string;
}

export interface TravelerSpec {
  id: string;
  name: string;
  max_drive_h_per_day: number;
  max_solo_drive_h_per_day: number;
  can_drive_truck: boolean;
  age_under_25: boolean;
  solo_driving_penalty_usd: number;
  require_solo_margin: boolean;
  min_savings_usd: number;
  min_savings_frac: number;
}

export type VehicleFate =
  | "drive"
  | "tow"
  | "ship_open"
  | "ship_enclosed"
  | "sell_at_origin"
  | "buy_at_dest";

export interface VehicleSpec {
  id: string;
  name: string;
  fuel: "regular" | "premium" | "diesel";
  mpg_hwy: number;
  mpg_towing_light: number;
  mpg_towing_heavy: number;
  cargo_cuft_solo: number;
  cargo_cuft_shared: number;
  cargo_lb: number;
  curb_lb: number;
  tow_rating_lb: number;
  tongue_limit_lb: number;
  has_hitch: boolean;
  hitch_install_usd: number;
  chain_fwd_avg: boolean;
  allowed_fates: VehicleFate[];
  condition_risk_trip: number;
  breakdown_cost_usd: number;
  origin_sale_usd: RangeValue;
  dest_sale_usd: RangeValue;
  dest_registration_usd: number;
  replacement: Record<string, unknown> | null;
}

export interface InventoryItem {
  id: string;
  name: string;
  qty: number;
  cuft_each: number;
  lb_each: number;
  essential: boolean;
  fragile: boolean;
  decision: "take" | "optimize" | "leave";
  location: string;
  replace_new_usd: number;
  replace_used_usd: number;
  resale_usd: number;
  p_sell: number;
}

export interface MoveScenario {
  id: string;
  name: string;
  description: string;
  dates: {
    earliest_departure: string;
    latest_arrival: string;
    max_trip_days: number;
    cargo_deadline: string;
    second_car_grace_days: number;
    holidays: string[];
  };
  travelers: TravelerSpec[];
  trip: {
    buffer_days_required: number;
    moving_speed_car_mph: number;
    moving_speed_towing_mph: number;
    moving_speed_truck_mph: number;
    stop_overhead_frac: number;
    food_incremental_usd_per_person_day: number;
  };
  cargo: {
    inventory_margin_frac: number;
    packing_efficiency: number;
    packing_supplies_usd: number;
    ship_lead_days: number;
    bulky_threshold_cuft: number;
    default_car_cargo_lb: number;
  };
  furniture: {
    dest_sales_tax_frac: number;
    replace_hassle_usd_per_row: number;
  };
  risk: {
    snow_aversion_usd: number;
    chain_aversion_usd: number;
    high_mile_aversion_usd: number;
  };
  vehicles: VehicleSpec[];
  market: {
    default_fuel_region: string;
    routes: Array<{
      id: string;
      name: string;
      family: string;
      miles: number;
      tolls_usd: number;
      hassle_usd: number;
      snow_delay_p: number;
      snow_drive_p: number;
      chain_p_tow: number;
      chain_p_awd: number;
      mi_above_5000ft: number;
      segments: Array<{ region: string; miles: number }>;
    }>;
    staging: Array<{
      id: string;
      name: string;
      location: string;
      dispatch_origin: string;
      extra_days: number;
      extra_truck_miles: number;
      permission_risk: number;
      note: string;
    }>;
    [key: string]: unknown;
  };
  inventory: InventoryItem[];
}

export interface PlanResult {
  label: string;
  display_label: string;
  config: {
    label: string;
    mode_label: string;
    road_vehicles: string[];
    truck_id: string | null;
    roof_box_on: string | null;
    trailer_id: string | null;
    vehicle_fates: Record<string, string>;
    flyer_count: number;
    road_people_count: number;
    solo_margin_flagged: boolean;
  };
  service_id: string | null;
  service_name: string | null;
  staging_id: string;
  route_id: string;
  cost_lines: Record<string, number>;
  total_usd: number;
  days: number;
  drive_h: number;
  cap_h: number;
  arrive: string;
  cargo_arrive: string;
  car_note: string;
  staging_note: string;
  flags: string[];
  take_furniture: string[];
  cargo_cuft: number;
  cargo_lb: number;
  effort: number;
  solo_margin_flagged: boolean;
}

export interface RejectionEntry {
  reason: string;
  count: number;
  examples: string[];
}

export interface SensitivityRow {
  case_name: string;
  winner_label: string | null;
  total_usd: number | null;
  delta_usd: number;
  changed: boolean;
}

export interface FullAnalysisResponse {
  scenario: MoveScenario;
  solve: {
    plans: PlanResult[];
    rejected: RejectionEntry[];
    n_configs: number;
    n_eval: number;
    n_feasible: number;
  };
  winner: {
    winner: PlanResult | null;
    solo_best: PlanResult | null;
    solo_saving_usd: number;
    solo_strong: boolean;
    range_lo_usd: number;
    range_hi_usd: number;
  };
  sensitivity: SensitivityRow[];
  markdown_report: string;
  tornado_svg_dark: string;
  tornado_svg_light: string;
}

export interface LoanAnalysisResult {
  out_the_door_usd: number;
  financed_usd: number;
  monthly_payment_usd: number;
  total_interest_usd: number;
  total_paid_usd: number;
}
