import React, { useEffect, useState } from "react";
import { SplitPaneLayout, WheelSafeNumberInput } from "@dontkwo/astryx-ui";
import { moveEngine } from "./engineClient";
import { formatMoney } from "./PlansPanel";
import { moveStyles, sx } from "./styles";
import type { FullAnalysisResponse, LoanAnalysisResult } from "./types";

interface SensitivityLoanPanelProps {
  analysis: FullAnalysisResponse;
  theme: "dark" | "light";
}

export function SensitivityLoanPanel({
  analysis,
  theme,
}: SensitivityLoanPanelProps): React.ReactElement {
  const [priceUsd, setPriceUsd] = useState<number>(31000);
  const [taxPct, setTaxPct] = useState<number>(10.2);
  const [downUsd, setDownUsd] = useState<number>(5000);
  const [aprPct, setAprPct] = useState<number>(6.0);
  const [months, setMonths] = useState<number>(60);
  const [loanResult, setLoanResult] = useState<LoanAnalysisResult | null>(null);

  useEffect(() => {
    let cancelled = false;
    void moveEngine
      .analyzeLoan({
        quote: {
          price_usd: priceUsd,
          tax_frac: taxPct / 100,
          doc_fee_usd: 200,
          registration_usd: 320,
        },
        down_payment_usd: downUsd,
        apr: aprPct / 100,
        months,
      })
      .then((res) => {
        if (!cancelled) setLoanResult(res);
      });
    return () => {
      cancelled = true;
    };
  }, [priceUsd, taxPct, downUsd, aprPct, months]);

  const svgMarkup = theme === "light" ? analysis.tornado_svg_light : analysis.tornado_svg_dark;
  const svgSrc = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgMarkup)}`;

  return (
    <div {...sx("", moveStyles.panelSection)}>
      <SplitPaneLayout
        primary={
          <div {...sx("", moveStyles.panelSection)}>
            <h3 {...sx("", moveStyles.sectionTitle)}>One-at-a-Time Cost Sensitivity</h3>
            <div id="tornadoSvgHost" {...sx("", moveStyles.svgHost)}>
              <img src={svgSrc} alt="Sensitivity tornado chart" style={{ width: "100%", height: "auto", display: "block" }} />
            </div>
            <div {...sx("", moveStyles.tableWrap)}>
              <table {...sx("", moveStyles.table)}>
                <thead>
                  <tr>
                    <th {...sx("", moveStyles.th)}>Assumption Shift</th>
                    <th {...sx("", moveStyles.th)}>Total</th>
                    <th {...sx("", moveStyles.th)}>Winner Flipped?</th>
                  </tr>
                </thead>
                <tbody>
                  {analysis.sensitivity.map((row) => (
                    <tr key={row.case_name}>
                      <td {...sx("", moveStyles.td)}>{row.case_name}</td>
                      <td {...sx("", moveStyles.td)}>
                        {row.total_usd !== null ? formatMoney(row.total_usd) : "--"}
                      </td>
                      <td {...sx("", moveStyles.td)}>{row.changed ? "YES" : "No"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        }
        secondary={
          <div {...sx("", moveStyles.panelSection)}>
            <h3 {...sx("", moveStyles.sectionTitle)}>Replacement Vehicle Cash vs Loan</h3>
            <div {...sx("", moveStyles.surfaceBox)}>
              <div {...sx("", moveStyles.topActions)}>
                <label {...sx("", moveStyles.inlineField)}>
                  Price ($)
                  <WheelSafeNumberInput
                    testId="loan.price_usd"
                    ariaLabel="Vehicle price USD"
                    min={1000}
                    max={250000}
                    value={priceUsd}
                    onChange={setPriceUsd}
                  />
                </label>
                <label {...sx("", moveStyles.inlineField)}>
                  Tax (%)
                  <WheelSafeNumberInput
                    testId="loan.tax_pct"
                    ariaLabel="Sales tax percentage"
                    min={0}
                    max={25}
                    step={0.1}
                    value={taxPct}
                    onChange={setTaxPct}
                  />
                </label>
                <label {...sx("", moveStyles.inlineField)}>
                  Down ($)
                  <WheelSafeNumberInput
                    testId="loan.down_usd"
                    ariaLabel="Down payment USD"
                    min={0}
                    max={200000}
                    value={downUsd}
                    onChange={setDownUsd}
                  />
                </label>
                <label {...sx("", moveStyles.inlineField)}>
                  APR (%)
                  <WheelSafeNumberInput
                    testId="loan.apr_pct"
                    ariaLabel="Loan APR percentage"
                    min={0}
                    max={25}
                    step={0.1}
                    value={aprPct}
                    onChange={setAprPct}
                  />
                </label>
                <label {...sx("", moveStyles.inlineField)}>
                  Months
                  <WheelSafeNumberInput
                    testId="loan.months"
                    ariaLabel="Loan term in months"
                    min={12}
                    max={96}
                    step={12}
                    value={months}
                    onChange={setMonths}
                  />
                </label>
              </div>
            </div>

            {loanResult && (
              <div {...sx("", moveStyles.kpiStrip)}>
                <div {...sx("", moveStyles.kpiItem)}>
                  <span {...sx("", moveStyles.kpiLabel)}>Out-the-Door</span>
                  <span {...sx("", moveStyles.kpiValue)}>
                    {formatMoney(loanResult.out_the_door_usd)}
                  </span>
                </div>
                <div {...sx("", moveStyles.kpiItem)}>
                  <span {...sx("", moveStyles.kpiLabel)}>Financed Principal</span>
                  <span {...sx("", moveStyles.kpiValue)}>
                    {formatMoney(loanResult.financed_usd)}
                  </span>
                </div>
                <div {...sx("", moveStyles.kpiItem)}>
                  <span {...sx("", moveStyles.kpiLabel)}>Monthly Payment</span>
                  <span id="loanMonthlyValue" {...sx("", moveStyles.kpiValue)}>
                    ${loanResult.monthly_payment_usd.toFixed(2)}/mo
                  </span>
                </div>
                <div {...sx("", moveStyles.kpiItem)}>
                  <span {...sx("", moveStyles.kpiLabel)}>Total Interest</span>
                  <span {...sx("", moveStyles.kpiValue)}>
                    {formatMoney(loanResult.total_interest_usd)}
                  </span>
                </div>
              </div>
            )}
          </div>
        }
      />
    </div>
  );
}
