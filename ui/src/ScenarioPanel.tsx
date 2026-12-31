import React from "react";
import { WheelSafeNumberInput } from "@dontkwo/astryx-ui";
import { formatFateLabel } from "./PlansPanel";
import { moveStyles, sx } from "./styles";
import type { MoveScenario, VehicleFate } from "./types";

interface ScenarioPanelProps {
  scenario: MoveScenario;
  onUpdate: (next: MoveScenario) => void;
}

const ALL_FATES: VehicleFate[] = [
  "drive",
  "tow",
  "ship_open",
  "ship_enclosed",
  "sell_at_origin",
  "buy_at_dest",
];

export function ScenarioPanel({ scenario, onUpdate }: ScenarioPanelProps): React.ReactElement {
  const addTraveler = (): void => {
    const idx = scenario.travelers.length + 1;
    onUpdate({
      ...scenario,
      travelers: [
        ...scenario.travelers,
        {
          id: `traveler_${idx}`,
          name: `Traveler ${idx}`,
          max_drive_h_per_day: 10,
          max_solo_drive_h_per_day: 9,
          can_drive_truck: false,
          age_under_25: false,
          solo_driving_penalty_usd: 0,
          require_solo_margin: false,
          min_savings_usd: 0,
          min_savings_frac: 0,
        },
      ],
    });
  };

  const toggleVehicleFate = (vehIdx: number, fate: VehicleFate): void => {
    const veh = scenario.vehicles[vehIdx];
    const has = veh.allowed_fates.includes(fate);
    const nextFates = has
      ? veh.allowed_fates.filter((f) => f !== fate)
      : [...veh.allowed_fates, fate];
    if (nextFates.length === 0) return;
    const nextVehicles = scenario.vehicles.map((v, idx) =>
      idx === vehIdx ? { ...v, allowed_fates: nextFates } : v
    );
    onUpdate({ ...scenario, vehicles: nextVehicles });
  };

  return (
    <div {...sx("", moveStyles.panelSection)}>
      <div {...sx("", moveStyles.surfaceBox)}>
        <h3 {...sx("", moveStyles.sectionTitle)}>Trip Window & Speed</h3>
        <div {...sx("", moveStyles.topActions)}>
          <label {...sx("", moveStyles.inlineField)}>
            Max Trip Days
            <WheelSafeNumberInput
              testId="scenario.max_days"
              ariaLabel="Max trip days"
              min={1}
              max={30}
              value={scenario.dates.max_trip_days}
              onChange={(val) =>
                onUpdate({ ...scenario, dates: { ...scenario.dates, max_trip_days: Math.max(1, val) } })
              }
            />
          </label>
          <label {...sx("", moveStyles.inlineField)}>
            Weather Buffer Days
            <WheelSafeNumberInput
              testId="scenario.buffer_days"
              ariaLabel="Weather buffer days"
              min={0}
              max={5}
              value={scenario.trip.buffer_days_required}
              onChange={(val) =>
                onUpdate({ ...scenario, trip: { ...scenario.trip, buffer_days_required: Math.max(0, val) } })
              }
            />
          </label>
          <label {...sx("", moveStyles.inlineField)}>
            Car Speed (mph)
            <WheelSafeNumberInput
              testId="scenario.car_speed"
              ariaLabel="Highway car speed"
              min={30}
              max={85}
              value={scenario.trip.moving_speed_car_mph}
              onChange={(val) =>
                onUpdate({ ...scenario, trip: { ...scenario.trip, moving_speed_car_mph: Math.max(30, val) } })
              }
            />
          </label>
        </div>
      </div>

      <div {...sx("", moveStyles.surfaceBox)}>
        <div {...sx("", moveStyles.headerBadgeRow)}>
          <h3 {...sx("", moveStyles.sectionTitle)}>Travelers ({scenario.travelers.length})</h3>
          <button
            type="button"
            data-testid="scenario.add_traveler"
            onClick={addTraveler}
            {...sx("", moveStyles.actionBtn)}
          >
            Add Traveler
          </button>
        </div>
        <div {...sx("", moveStyles.tableWrap)}>
          <table {...sx("", moveStyles.table)}>
            <thead>
              <tr>
                <th {...sx("", moveStyles.th)}>Name</th>
                <th {...sx("", moveStyles.th)}>Solo Max h/day</th>
                <th {...sx("", moveStyles.th)}>Can Drive Truck</th>
                <th {...sx("", moveStyles.th)}>Remove</th>
              </tr>
            </thead>
            <tbody>
              {scenario.travelers.map((tr, idx) => (
                <tr key={tr.id}>
                  <td {...sx("", moveStyles.td)}>
                    <input
                      type="text"
                      data-testid="scenario.traveler_name"
                      data-tid={`scenario.traveler_name_${idx}`}
                      aria-label={`Traveler ${idx + 1} name`}
                      value={tr.name}
                      onChange={(e) => {
                        const travelers = scenario.travelers.map((item, i) =>
                          i === idx ? { ...item, name: e.target.value } : item
                        );
                        onUpdate({ ...scenario, travelers });
                      }}
                      {...sx("", moveStyles.textInput)}
                    />
                  </td>
                  <td {...sx("", moveStyles.td)}>
                    <WheelSafeNumberInput
                      ariaLabel={`${tr.name} solo max drive hours per day`}
                      min={2}
                      max={18}
                      value={tr.max_solo_drive_h_per_day}
                      onChange={(val) => {
                        const travelers = scenario.travelers.map((item, i) =>
                          i === idx ? { ...item, max_solo_drive_h_per_day: Math.max(2, val) } : item
                        );
                        onUpdate({ ...scenario, travelers });
                      }}
                    />
                  </td>
                  <td {...sx("", moveStyles.td)}>
                    <label {...sx("", moveStyles.checkLabel)}>
                      <input
                        type="checkbox"
                        data-testid="scenario.traveler_truck"
                        data-tid={`scenario.traveler_truck_${idx}`}
                        checked={tr.can_drive_truck}
                        onChange={(e) => {
                          const travelers = scenario.travelers.map((item, i) =>
                            i === idx ? { ...item, can_drive_truck: e.target.checked } : item
                          );
                          onUpdate({ ...scenario, travelers });
                        }}
                      />
                      Truck Eligible
                    </label>
                  </td>
                  <td {...sx("", moveStyles.td)}>
                    <button
                      type="button"
                      data-testid="scenario.traveler_remove"
                      data-tid={`scenario.traveler_remove_${idx}`}
                      disabled={scenario.travelers.length <= 1}
                      onClick={() => {
                        const travelers = scenario.travelers.filter((_, i) => i !== idx);
                        onUpdate({ ...scenario, travelers });
                      }}
                      {...sx("", moveStyles.actionBtn)}
                    >
                      Remove
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      <div {...sx("", moveStyles.surfaceBox)}>
        <h3 {...sx("", moveStyles.sectionTitle)}>Vehicles & Allowed Fates ({scenario.vehicles.length})</h3>
        <div {...sx("", moveStyles.tableWrap)}>
          <table {...sx("", moveStyles.table)}>
            <thead>
              <tr>
                <th {...sx("", moveStyles.th)}>Vehicle</th>
                <th {...sx("", moveStyles.th)}>Highway MPG</th>
                <th {...sx("", moveStyles.th)}>Solo Cargo (cu ft)</th>
                <th {...sx("", moveStyles.th)}>Allowed Fates</th>
              </tr>
            </thead>
            <tbody>
              {scenario.vehicles.map((veh, idx) => (
                <tr key={veh.id}>
                  <td {...sx("", moveStyles.td)}>{veh.name}</td>
                  <td {...sx("", moveStyles.td)}>
                    <WheelSafeNumberInput
                      ariaLabel={`${veh.name} highway MPG`}
                      min={5}
                      max={80}
                      value={veh.mpg_hwy}
                      onChange={(val) => {
                        const vehicles = scenario.vehicles.map((v, i) =>
                          i === idx ? { ...v, mpg_hwy: Math.max(5, val) } : v
                        );
                        onUpdate({ ...scenario, vehicles });
                      }}
                    />
                  </td>
                  <td {...sx("", moveStyles.td)}>
                    <WheelSafeNumberInput
                      ariaLabel={`${veh.name} solo cargo capacity cubic feet`}
                      min={5}
                      max={150}
                      value={veh.cargo_cuft_solo}
                      onChange={(val) => {
                        const vehicles = scenario.vehicles.map((v, i) =>
                          i === idx ? { ...v, cargo_cuft_solo: Math.max(5, val) } : v
                        );
                        onUpdate({ ...scenario, vehicles });
                      }}
                    />
                  </td>
                  <td {...sx("", moveStyles.td)}>
                    <div {...sx("", moveStyles.pillGroup)}>
                      {ALL_FATES.map((fate) => {
                        const active = veh.allowed_fates.includes(fate);
                        return (
                          <button
                            key={fate}
                            type="button"
                            data-testid="scenario.vehicle_fate"
                            data-tid={`scenario.vehicle_fate_${idx}_${fate}`}
                            onClick={() => toggleVehicleFate(idx, fate)}
                            {...sx("", moveStyles.pillBtn, active && moveStyles.pillBtnActive)}
                          >
                            {formatFateLabel(fate)}
                          </button>
                        );
                      })}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
