import React from "react";
import { StyledFilePicker, WheelSafeNumberInput } from "@dontkwo/astryx-ui";
import { moveStyles, sx } from "./styles";
import type { InventoryItem, MoveScenario } from "./types";

interface InventoryPanelProps {
  scenario: MoveScenario;
  onUpdate: (next: MoveScenario) => void;
  onImportCsvFile: (file: File) => void;
}

export function InventoryPanel({
  scenario,
  onUpdate,
  onImportCsvFile,
}: InventoryPanelProps): React.ReactElement {
  const totalCuft = scenario.inventory.filter((i) => i.decision !== "leave").reduce((acc, i) => acc + i.qty * i.cuft_each, 0);
  const totalLb = scenario.inventory.filter((i) => i.decision !== "leave").reduce((acc, i) => acc + i.qty * i.lb_each, 0);

  const addItem = (): void => {
    const idx = scenario.inventory.length + 1;
    const item: InventoryItem = {
      id: `item_${idx}`,
      name: `Custom Item ${idx}`,
      qty: 1,
      cuft_each: 12,
      lb_each: 45,
      essential: false,
      fragile: false,
      decision: "optimize",
      location: scenario.market.staging[0]?.location ?? "origin",
      replace_new_usd: 420,
      replace_used_usd: 200,
      resale_usd: 90,
      p_sell: 0.6,
    };
    onUpdate({ ...scenario, inventory: [...scenario.inventory, item] });
  };

  return (
    <div {...sx("", moveStyles.panelSection)}>
      <div {...sx("", moveStyles.headerBadgeRow)}>
        <div {...sx("", moveStyles.kpiStrip)}>
          <div {...sx("", moveStyles.kpiItem)}>
            <span {...sx("", moveStyles.kpiLabel)}>Active Cargo Volume</span>
            <span {...sx("", moveStyles.kpiValue)}>{totalCuft.toFixed(0)} cu ft</span>
          </div>
          <div {...sx("", moveStyles.kpiItem)}>
            <span {...sx("", moveStyles.kpiLabel)}>Active Weight</span>
            <span {...sx("", moveStyles.kpiValue)}>{totalLb.toFixed(0)} lb</span>
          </div>
        </div>
        <div {...sx("", moveStyles.topActions)}>
          <StyledFilePicker
            label="Import Cargo CSV"
            accept=".csv,text/csv"
            onSelectFile={onImportCsvFile}
          />
          <button
            type="button"
            data-testid="inventory.add_item"
            onClick={addItem}
            {...sx("", moveStyles.primaryBtn)}
          >
            Add Inventory Item
          </button>
        </div>
      </div>

      <div {...sx("", moveStyles.tableWrap)}>
        <table {...sx("", moveStyles.table)}>
          <thead>
            <tr>
              <th {...sx("", moveStyles.th)}>Item</th>
              <th {...sx("", moveStyles.th)}>Decision</th>
              <th {...sx("", moveStyles.th)}>Qty</th>
              <th {...sx("", moveStyles.th)}>Cu Ft Each</th>
              <th {...sx("", moveStyles.th)}>Lb Each</th>
              <th {...sx("", moveStyles.th)}>Replace New ($)</th>
              <th {...sx("", moveStyles.th)}>Remove</th>
            </tr>
          </thead>
          <tbody>
            {scenario.inventory.map((it, idx) => (
              <tr key={it.id}>
                <td {...sx("", moveStyles.td)}>
                  <input
                    type="text"
                    data-testid="inventory.item_name"
                    data-tid={`inventory.item_name_${idx}`}
                    aria-label={`Item ${idx + 1} name`}
                    value={it.name || it.id}
                    onChange={(e) => {
                      const inventory = scenario.inventory.map((row, rIdx) =>
                        rIdx === idx ? { ...row, name: e.target.value } : row
                      );
                      onUpdate({ ...scenario, inventory });
                    }}
                    {...sx("", moveStyles.textInput)}
                  />
                </td>
                <td {...sx("", moveStyles.td)}>
                  <select
                    data-testid="inventory.item_decision"
                    data-tid={`inventory.item_decision_${idx}`}
                    aria-label={`Decision for ${it.name || it.id}`}
                    value={it.decision}
                    onChange={(e) => {
                      const decision = e.target.value as InventoryItem["decision"];
                      const inventory = scenario.inventory.map((row, rIdx) =>
                        rIdx === idx ? { ...row, decision } : row
                      );
                      onUpdate({ ...scenario, inventory });
                    }}
                    {...sx("", moveStyles.selectInput)}
                  >
                    <option value="take">Keep (Must Move)</option>
                    <option value="optimize">Optimize (Move vs Replace)</option>
                    <option value="leave">Leave Behind</option>
                  </select>
                </td>
                <td {...sx("", moveStyles.td)}>
                  <WheelSafeNumberInput
                    ariaLabel={`Quantity for ${it.name || it.id}`}
                    min={0}
                    max={100}
                    value={it.qty}
                    onChange={(val) => {
                      const inventory = scenario.inventory.map((row, rIdx) =>
                        rIdx === idx ? { ...row, qty: Math.max(0, val) } : row
                      );
                      onUpdate({ ...scenario, inventory });
                    }}
                  />
                </td>
                <td {...sx("", moveStyles.td)}>
                  <WheelSafeNumberInput
                    ariaLabel={`Cubic feet each for ${it.name || it.id}`}
                    min={0}
                    max={500}
                    value={it.cuft_each}
                    onChange={(val) => {
                      const inventory = scenario.inventory.map((row, rIdx) =>
                        rIdx === idx ? { ...row, cuft_each: Math.max(0, val) } : row
                      );
                      onUpdate({ ...scenario, inventory });
                    }}
                  />
                </td>
                <td {...sx("", moveStyles.td)}>
                  <WheelSafeNumberInput
                    ariaLabel={`Weight in pounds each for ${it.name || it.id}`}
                    min={0}
                    max={5000}
                    value={it.lb_each}
                    onChange={(val) => {
                      const inventory = scenario.inventory.map((row, rIdx) =>
                        rIdx === idx ? { ...row, lb_each: Math.max(0, val) } : row
                      );
                      onUpdate({ ...scenario, inventory });
                    }}
                  />
                </td>
                <td {...sx("", moveStyles.td)}>
                  <WheelSafeNumberInput
                    ariaLabel={`Replacement new cost for ${it.name || it.id}`}
                    min={0}
                    max={50000}
                    value={it.replace_new_usd}
                    onChange={(val) => {
                      const inventory = scenario.inventory.map((row, rIdx) =>
                        rIdx === idx ? { ...row, replace_new_usd: Math.max(0, val) } : row
                      );
                      onUpdate({ ...scenario, inventory });
                    }}
                  />
                </td>
                <td {...sx("", moveStyles.td)}>
                  <button
                    type="button"
                    data-testid="inventory.item_remove"
                    data-tid={`inventory.item_remove_${idx}`}
                    onClick={() => {
                      const inventory = scenario.inventory.filter((_, rIdx) => rIdx !== idx);
                      onUpdate({ ...scenario, inventory });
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
  );
}
