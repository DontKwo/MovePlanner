import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  AppShell,
  ConfirmDialog,
  EmptyState,
  ErrorBanner,
  IconCrossfade,
  MoreOptionsMenu,
  RubberBandScroll,
  StyledFilePicker,
  useConfirmPulse,
} from "@dontkwo/astryx-ui";
import { moveEngine } from "./engineClient";
import { InventoryPanel } from "./InventoryPanel";
import { PlansPanel } from "./PlansPanel";
import { ScenarioPanel } from "./ScenarioPanel";
import { SensitivityLoanPanel } from "./SensitivityLoanPanel";
import { moveStyles, sx } from "./styles";
import type { FullAnalysisResponse, MoveScenario, PresetSummary } from "./types";

const THEME_KEY = "moveplanner_theme";

function downloadText(filename: string, content: string, mimeType: string): void {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

function SunSvg(): React.ReactElement {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41" />
    </svg>
  );
}

function MoonSvg(): React.ReactElement {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z" />
    </svg>
  );
}

export function App(): React.ReactElement {
  const [theme, setTheme] = useState<"dark" | "light">(() => {
    const saved = typeof window !== "undefined" ? window.localStorage.getItem(THEME_KEY) : null;
    return saved === "light" ? "light" : "dark";
  });
  const [activeTab, setActiveTab] = useState<"plans" | "scenario" | "inventory" | "sensitivity">("plans");
  const [presets, setPresets] = useState<PresetSummary[]>([]);
  const [selectedPresetId, setSelectedPresetId] = useState<string>("sample_cross_country");
  const [scenario, setScenario] = useState<MoveScenario | null>(null);
  const [analysis, setAnalysis] = useState<FullAnalysisResponse | null>(null);
  const [busy, setBusy] = useState<boolean>(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [confirmResetOpen, setConfirmResetOpen] = useState<boolean>(false);
  const resetButton = useRef<HTMLButtonElement>(null);
  const { pulsing, triggerPulse } = useConfirmPulse();

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    window.localStorage.setItem(THEME_KEY, theme);
  }, [theme]);

  useEffect(() => {
    document.body.setAttribute("aria-busy", busy ? "true" : "false");
    if (!busy) document.body.removeAttribute("aria-busy");
  }, [busy]);

  const solveScenario = useCallback(async (scen: MoveScenario): Promise<void> => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const resp = await moveEngine.solveFull(scen);
      setAnalysis(resp);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }, []);

  const loadPresetById = useCallback(
    async (id: string, catalog: PresetSummary[]): Promise<void> => {
      const match = catalog.find((p) => p.id === id) ?? catalog[0];
      if (!match) return;
      setBusy(true);
      setErrorMsg(null);
      try {
        const parsed = await moveEngine.parseYaml(match.yaml);
        setScenario(parsed);
        const resp = await moveEngine.solveFull(parsed);
        setAnalysis(resp);
      } catch (err) {
        setErrorMsg(err instanceof Error ? err.message : String(err));
      } finally {
        setBusy(false);
      }
    },
    []
  );

  useEffect(() => {
    let active = true;
    void moveEngine.listPresets().then((list) => {
      if (!active) return;
      setPresets(list);
      if (list.length > 0) {
        void loadPresetById(selectedPresetId, list);
      }
    });
    return () => {
      active = false;
    };
  }, [loadPresetById, selectedPresetId]);

  const handleUpdateScenario = (next: MoveScenario): void => {
    setScenario(next);
    void solveScenario(next);
  };

  const handleImportCsv = async (file: File): Promise<void> => {
    try {
      const text = await file.text();
      const items = await moveEngine.importCsv(text);
      if (scenario) {
        handleUpdateScenario({ ...scenario, inventory: items });
        triggerPulse();
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleImportYaml = async (file: File): Promise<void> => {
    try {
      const text = await file.text();
      const parsed = await moveEngine.parseYaml(text);
      handleUpdateScenario(parsed);
      triggerPulse();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleExportMarkdown = (): void => {
    if (!analysis || !scenario) return;
    downloadText(`${scenario.id}_report.md`, analysis.markdown_report, "text/markdown");
    triggerPulse();
  };

  const closeReset = (): void => {
    setConfirmResetOpen(false);
    requestAnimationFrame((): void => { resetButton.current?.focus(); });
  };

  return (
    <>
    <AppShell
      blocked={confirmResetOpen}
      markText="MP"
      title="MovePlanner"
      subtitle="Combinatorial Relocation & Loan Optimizer"
      headerActions={
        <div {...sx("", moveStyles.topActions)}>
          <select
            aria-label="Scenario preset"
            data-testid="header.preset_select"
            value={selectedPresetId}
            onChange={(e) => setSelectedPresetId(e.target.value)}
            {...sx("", moveStyles.selectInput)}
          >
            {presets.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>

          <button
            type="button"
            data-testid="header.recalculate"
            disabled={busy || !scenario}
            onClick={() => {
              if (scenario) {
                void solveScenario(scenario);
                triggerPulse();
              }
            }}
            {...sx(pulsing ? "ui-confirm-pulse" : "", moveStyles.primaryBtn)}
          >
            {busy ? "Solving..." : "Re-Solve Plans"}
          </button>

          <MoreOptionsMenu>
            <div {...sx("", moveStyles.topActions)}>
              <StyledFilePicker
                label="Import Scenario YAML"
                accept=".yaml,.yml,.json"
                onSelectFile={(file) => {
                  void handleImportYaml(file);
                }}
              />
              <button
                type="button"
                data-testid="more.export_md"
                onClick={handleExportMarkdown}
                {...sx("", moveStyles.actionBtn)}
              >
                Export Markdown Report
              </button>
              <button
                type="button"
                data-testid="more.reset_preset"
                ref={resetButton}
                onClick={() => setConfirmResetOpen(true)}
                {...sx("", moveStyles.actionBtn)}
              >
                Reset Preset Defaults
              </button>
            </div>
          </MoreOptionsMenu>

          <button
            type="button"
            aria-label={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
            data-testid="header.theme_toggle"
            onClick={() => setTheme((prev) => (prev === "dark" ? "light" : "dark"))}
            {...sx("", moveStyles.actionBtn)}
          >
            <IconCrossfade
              active={theme === "dark"}
              whenActive={<SunSvg />}
              whenIdle={<MoonSvg />}
              label={theme === "dark" ? "Dark theme active" : "Light theme active"}
            />
          </button>
        </div>
      }
    >
      <RubberBandScroll>
        <div {...sx("", moveStyles.panelSection)}>
          <div {...sx("", moveStyles.headerBadgeRow)}>
            <div role="tablist" aria-label="Workspace views" {...sx("", moveStyles.tabBar)}>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "plans"}
                data-testid="nav.plans"
                onClick={() => setActiveTab("plans")}
                {...sx("", moveStyles.tabBtn, activeTab === "plans" && moveStyles.tabBtnActive)}
              >
                Ranked Plans
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "scenario"}
                data-testid="nav.scenario"
                onClick={() => setActiveTab("scenario")}
                {...sx("", moveStyles.tabBtn, activeTab === "scenario" && moveStyles.tabBtnActive)}
              >
                Scenario & Fleet
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "inventory"}
                data-testid="nav.inventory"
                onClick={() => setActiveTab("inventory")}
                {...sx("", moveStyles.tabBtn, activeTab === "inventory" && moveStyles.tabBtnActive)}
              >
                Cargo Inventory
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "sensitivity"}
                data-testid="nav.sensitivity"
                onClick={() => setActiveTab("sensitivity")}
                {...sx("", moveStyles.tabBtn, activeTab === "sensitivity" && moveStyles.tabBtnActive)}
              >
                Sensitivity & Loan
              </button>
            </div>
          </div>

          {errorMsg && <ErrorBanner message={errorMsg} isError />}

          {!analysis || !scenario ? (
            <EmptyState
              title="Loading MovePlanner engine"
              hint="Compiling WebAssembly solver and evaluating household scenarios."
            />
          ) : (
            <>
              {activeTab === "plans" && <PlansPanel analysis={analysis} />}
              {activeTab === "scenario" && (
                <ScenarioPanel scenario={scenario} onUpdate={handleUpdateScenario} />
              )}
              {activeTab === "inventory" && (
                <InventoryPanel
                  scenario={scenario}
                  onUpdate={handleUpdateScenario}
                  onImportCsvFile={(file) => {
                    void handleImportCsv(file);
                  }}
                />
              )}
              {activeTab === "sensitivity" && (
                <SensitivityLoanPanel analysis={analysis} theme={theme} />
              )}
            </>
          )}
        </div>
      </RubberBandScroll>
    </AppShell>

      <ConfirmDialog
        open={confirmResetOpen}
        title="Reset scenario changes?"
        message="This reloads the selected preset defaults and discards custom unsaved edits."
        confirmLabel="Reset Scenario"
        onCancel={closeReset}
        onConfirm={() => {
          closeReset();
          void loadPresetById(selectedPresetId, presets);
        }}
      />
    </>
  );
}
