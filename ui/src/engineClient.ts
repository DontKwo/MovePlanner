import type {
  FullAnalysisResponse,
  InventoryItem,
  LoanAnalysisResult,
  MoveScenario,
  PresetSummary,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
    };
  }
}

interface PendingJob {
  resolve: (data: unknown) => void;
  reject: (err: Error) => void;
}

class MoveEngineClient {
  private worker: Worker | null = null;
  private nextId = 1;
  private pending = new Map<number, PendingJob>();

  public isTauriDesktop(): boolean {
    return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__?.invoke);
  }

  private getWorker(): Worker {
    if (!this.worker) {
      this.worker = new Worker(new URL("./moveWorker.ts", import.meta.url), { type: "module" });
      this.worker.onmessage = (ev: MessageEvent<{ id: number; ok: boolean; data?: unknown; error?: string }>): void => {
        const entry = this.pending.get(ev.data.id);
        if (!entry) {
          return;
        }
        this.pending.delete(ev.data.id);
        if (ev.data.ok) {
          entry.resolve(ev.data.data);
        } else {
          entry.reject(new Error(ev.data.error || "Move solver error"));
        }
      };
      this.worker.onerror = (ev: ErrorEvent): void => {
        for (const [id, entry] of this.pending.entries()) {
          entry.reject(new Error(ev.message || "Worker execution failed"));
          this.pending.delete(id);
        }
        this.worker?.terminate();
        this.worker = null;
      };
    }
    return this.worker;
  }

  private runOp<T>(op: string, payloadObj: unknown): Promise<T> {
    const payload = typeof payloadObj === "string" ? payloadObj : JSON.stringify(payloadObj);
    if (this.isTauriDesktop() && window.__TAURI_INTERNALS__?.invoke) {
      return window.__TAURI_INTERNALS__
        .invoke("engine_dispatch", { op, payload })
        .then((res) => (op === "to_yaml" ? (String(res) as T) : (JSON.parse(String(res)) as T)));
    }
    if (
      typeof window !== "undefined" &&
      window.location.protocol === "http:" &&
      window.location.hostname === "127.0.0.1" &&
      window.location.port !== "5173" &&
      window.location.port !== "4173"
    ) {
      return fetch(`/api/dispatch?op=${encodeURIComponent(op)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: payload,
        signal: AbortSignal.timeout(30000),
      }).then(async (resp) => {
        const text = await resp.text();
        if (!resp.ok) {
          let errMsg = `Request failed (${resp.status})`;
          try {
            const parsed = JSON.parse(text) as { error?: string };
            if (parsed.error) errMsg = parsed.error;
          } catch {
            // plain text fallback
          }
          throw new Error(errMsg);
        }
        return (op === "to_yaml" ? text : JSON.parse(text)) as T;
      });
    }
    return new Promise<T>((resolve, reject): void => {
      const id = this.nextId;
      this.nextId += 1;
      this.pending.set(id, {
        resolve: resolve as (data: unknown) => void,
        reject,
      });
      this.getWorker().postMessage({ id, op, payload });
    });
  }

  public listPresets(): Promise<PresetSummary[]> {
    return this.runOp<PresetSummary[]>("list_presets", "");
  }

  public parseYaml(yamlText: string): Promise<MoveScenario> {
    return this.runOp<MoveScenario>("parse_yaml", yamlText);
  }

  public toYaml(scen: MoveScenario): Promise<string> {
    return this.runOp<string>("to_yaml", scen);
  }

  public importCsv(csvText: string): Promise<InventoryItem[]> {
    return this.runOp<InventoryItem[]>("import_csv", csvText);
  }

  public solveFull(scen: MoveScenario): Promise<FullAnalysisResponse> {
    return this.runOp<FullAnalysisResponse>("solve_full", scen);
  }

  public analyzeLoan(payload: {
    quote: { price_usd: number; tax_frac: number; doc_fee_usd: number; registration_usd: number };
    down_payment_usd: number;
    apr: number;
    months: number;
  }): Promise<LoanAnalysisResult> {
    return this.runOp<LoanAnalysisResult>("analyze_loan", payload);
  }

  public exportReportNative(kind: "md" | "html", scen: MoveScenario): Promise<string> {
    if (this.isTauriDesktop() && window.__TAURI_INTERNALS__?.invoke) {
      return window.__TAURI_INTERNALS__
        .invoke("export_report", { kind, scenarioJson: JSON.stringify(scen) })
        .then((p) => String(p));
    }
    return Promise.reject(new Error("Native export only available inside desktop host"));
  }
}

export const moveEngine = new MoveEngineClient();
