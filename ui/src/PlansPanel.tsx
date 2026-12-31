import React, { useMemo, useState } from "react";
import { EmptyState, SplitPaneLayout } from "@dontkwo/astryx-ui";
import { moveStyles, sx } from "./styles";
import type { FullAnalysisResponse, PlanResult } from "./types";

interface PlansPanelProps {
  analysis: FullAnalysisResponse;
}

export function formatMoney(amountUsd: number): string {
  const rounded = Math.round(amountUsd);
  const abs = Math.abs(rounded).toLocaleString("en-US");
  return rounded < 0 ? `-$${abs}` : `$${abs}`;
}

export function formatFateLabel(raw: string): string {
  switch (raw) {
    case "drive":
      return "Drive";
    case "tow":
      return "Tow";
    case "ship_open":
      return "Ship (Open)";
    case "ship_enclosed":
      return "Ship (Enclosed)";
    case "sell_at_origin":
      return "Sell at Origin";
    case "buy_at_dest":
      return "Buy at Destination";
    default:
      return raw.replace(/_/g, " ");
  }
}

export function PlansPanel({ analysis }: PlansPanelProps): React.ReactElement {
  const plans = analysis.solve.plans;
  const winnerLabel = analysis.winner.winner?.label ?? "";
  const winnerIdx = Math.max(
    0,
    plans.findIndex((p) => p.label === winnerLabel)
  );
  const [selectedIndex, setSelectedIndex] = useState<number>(winnerIdx);
  const [showPruned, setShowPruned] = useState<boolean>(false);

  const activePlan: PlanResult | null = plans[selectedIndex] ?? analysis.winner.winner ?? null;

  const sortedCostLines = useMemo(() => {
    if (!activePlan) return [];
    return Object.entries(activePlan.cost_lines)
      .filter(([, amt]) => Math.abs(amt) >= 0.5)
      .sort((a, b) => Math.abs(b[1]) - Math.abs(a[1]));
  }, [activePlan]);

  if (plans.length === 0) {
    return (
      <div {...sx("", moveStyles.panelSection)}>
        <EmptyState
          title="No feasible plans fit every constraint"
          hint={`${analysis.solve.n_eval.toLocaleString("en-US")} route and fleet combinations were pruned. Inspect the rejection summary below or relax travel window / cargo constraints.`}
        />
        <PruneTable rejected={analysis.solve.rejected} />
      </div>
    );
  }

  return (
    <div {...sx("", moveStyles.panelSection)}>
      <div {...sx("", moveStyles.kpiStrip)} aria-label="Recommended plan summary">
        <div {...sx("", moveStyles.kpiItem)}>
          <span {...sx("", moveStyles.kpiLabel)}>Recommended Total</span>
          <span id="kpiWinnerTotal" {...sx("", moveStyles.kpiValue)}>
            {analysis.winner.winner ? formatMoney(analysis.winner.winner.total_usd) : "--"}
          </span>
        </div>
        <div {...sx("", moveStyles.kpiItem)}>
          <span {...sx("", moveStyles.kpiLabel)}>Optimistic to Pessimistic</span>
          <span {...sx("", moveStyles.kpiValue)}>
            {formatMoney(analysis.winner.range_lo_usd)} to {formatMoney(analysis.winner.range_hi_usd)}
          </span>
        </div>
        <div {...sx("", moveStyles.kpiItem)}>
          <span {...sx("", moveStyles.kpiLabel)}>Trip Duration</span>
          <span {...sx("", moveStyles.kpiValue)}>
            {analysis.winner.winner
              ? `${analysis.winner.winner.days} days (${analysis.winner.winner.drive_h.toFixed(1)} h)`
              : "--"}
          </span>
        </div>
        <div {...sx("", moveStyles.kpiItem)}>
          <span {...sx("", moveStyles.kpiLabel)}>Feasible / Evaluated</span>
          <span id="kpiFeasibleCount" {...sx("", moveStyles.kpiValue)}>
            {analysis.solve.n_feasible.toLocaleString("en-US")} / {analysis.solve.n_eval.toLocaleString("en-US")}
          </span>
        </div>
      </div>

      {analysis.winner.solo_best && !analysis.winner.solo_strong && (
        <div {...sx("", moveStyles.surfaceBox)}>
          <p {...sx("", moveStyles.mutedNote)}>
            Solo-driver guardrail applied: the solo option saves {formatMoney(analysis.winner.solo_saving_usd)}, which is below the configured minimum solo savings threshold, so the two-driver plan wins.
          </p>
        </div>
      )}

      <SplitPaneLayout
        primary={
          <div>
            <h3 {...sx("", moveStyles.sectionTitle)}>Ranked Feasible Plans ({plans.length})</h3>
            <div {...sx("", moveStyles.tableWrap)}>
              <table {...sx("", moveStyles.table)}>
                <thead>
                  <tr>
                    <th {...sx("", moveStyles.th)}>#</th>
                    <th {...sx("", moveStyles.th)}>Plan Setup</th>
                    <th {...sx("", moveStyles.th)}>Total</th>
                    <th {...sx("", moveStyles.th)}>Days</th>
                    <th {...sx("", moveStyles.th)}>Effort</th>
                  </tr>
                </thead>
                <tbody>
                  {plans.slice(0, 25).map((plan, idx) => (
                    <tr key={`${plan.label}-${idx}`}>
                      <td {...sx("", moveStyles.td)}>{idx + 1}</td>
                      <td {...sx("", moveStyles.td)}>
                        <button
                          type="button"
                          data-testid="plans.select_row"
                          data-tid={`plans.select_${idx}`}
                          onClick={() => setSelectedIndex(idx)}
                          {...sx("", moveStyles.rowBtn, idx === selectedIndex && moveStyles.rowBtnActive)}
                        >
                          {plan.label === winnerLabel ? "[Recommended] " : ""}
                          {plan.solo_margin_flagged ? "[Solo Guard] " : ""}
                          {plan.display_label || plan.label}
                        </button>
                      </td>
                      <td {...sx("", moveStyles.td)}>{formatMoney(plan.total_usd)}</td>
                      <td {...sx("", moveStyles.td)}>{plan.days}</td>
                      <td {...sx("", moveStyles.td)}>{plan.effort.toFixed(1)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        }
        secondary={
          activePlan ? (
            <div {...sx("", moveStyles.panelSection)}>
              <h3 {...sx("", moveStyles.sectionTitle)}>Plan Cost Breakdown</h3>
              <div {...sx("", moveStyles.surfaceBox)}>
                <h4 {...sx("", moveStyles.sectionTitle)}>{activePlan.display_label || activePlan.label}</h4>
                <p {...sx("", moveStyles.mutedNote)}>
                  Arrive {activePlan.arrive} | Cargo arrives {activePlan.cargo_arrive} | {activePlan.staging_note}
                </p>
                <p {...sx("", moveStyles.mutedNote)}>
                  Vehicle fates:{" "}
                  {Object.entries(activePlan.config.vehicle_fates)
                    .map(([vid, fate]) => `${vid}: ${formatFateLabel(fate)}`)
                    .join(" | ")}
                </p>
                {activePlan.flags.length > 0 && (
                  <p {...sx("", moveStyles.mutedNote)}>Flags: {activePlan.flags.join("; ")}</p>
                )}
              </div>
              <div {...sx("", moveStyles.tableWrap)}>
                <table {...sx("", moveStyles.table)}>
                  <thead>
                    <tr>
                      <th {...sx("", moveStyles.th)}>Cost Line</th>
                      <th {...sx("", moveStyles.th)}>Amount</th>
                    </tr>
                  </thead>
                  <tbody>
                    {sortedCostLines.map(([line, amt]) => (
                      <tr key={line}>
                        <td {...sx("", moveStyles.td)}>{line}</td>
                        <td {...sx("", moveStyles.td)}>{formatMoney(amt)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          ) : null
        }
      />

      <div>
        <button
          type="button"
          data-testid="plans.toggle_pruned"
          onClick={() => setShowPruned((prev) => !prev)}
          {...sx("", moveStyles.actionBtn)}
        >
          {showPruned
            ? "Hide Pruned Combinations"
            : `Inspect Pruned Combinations (${analysis.solve.rejected.length} reasons)`}
        </button>
      </div>

      {showPruned && <PruneTable rejected={analysis.solve.rejected} />}
    </div>
  );
}

function PruneTable({ rejected }: { rejected: FullAnalysisResponse["solve"]["rejected"] }): React.ReactElement {
  return (
    <div {...sx("", moveStyles.tableWrap)}>
      <table {...sx("", moveStyles.table)}>
        <thead>
          <tr>
            <th {...sx("", moveStyles.th)}>Prune Reason</th>
            <th {...sx("", moveStyles.th)}>Count</th>
            <th {...sx("", moveStyles.th)}>Example Setup</th>
          </tr>
        </thead>
        <tbody>
          {rejected.map((row) => (
            <tr key={row.reason}>
              <td {...sx("", moveStyles.td)}>{row.reason}</td>
              <td {...sx("", moveStyles.td)}>{row.count.toLocaleString("en-US")}</td>
              <td {...sx("", moveStyles.td)}>{row.examples[0] ?? "--"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
