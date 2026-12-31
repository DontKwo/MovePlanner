import initWasm, {
  analyze_loan_json,
  import_inventory_csv_json,
  list_presets_json,
  parse_yaml_to_json,
  scenario_json_to_yaml,
  solve_full_json,
} from "@moveplanner-wasm/moveplanner_wasm.js";
import wasmAssetUrl from "@moveplanner-wasm/moveplanner_wasm_bg.wasm?url";

let readyPromise: Promise<void> | null = null;

function decodeDataUrl(dataUrl: string): Uint8Array {
  const commaIdx = dataUrl.indexOf(",");
  const b64 = commaIdx >= 0 ? dataUrl.slice(commaIdx + 1) : dataUrl;
  const raw = atob(b64);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) {
    out[i] = raw.charCodeAt(i);
  }
  return out;
}

async function ensureReady(): Promise<void> {
  if (!readyPromise) {
    readyPromise = (async (): Promise<void> => {
      if (wasmAssetUrl.startsWith("data:")) {
        await initWasm({ module_or_path: decodeDataUrl(wasmAssetUrl) });
      } else {
        await initWasm({ module_or_path: wasmAssetUrl });
      }
    })();
  }
  await readyPromise;
}

export interface WorkerRequest {
  id: number;
  op: string;
  payload: string;
}

self.onmessage = async (ev: MessageEvent<WorkerRequest>): Promise<void> => {
  const { id, op, payload } = ev.data;
  try {
    await ensureReady();
    let result = "";
    switch (op) {
      case "list_presets":
        result = list_presets_json();
        break;
      case "parse_yaml":
        result = parse_yaml_to_json(payload);
        break;
      case "to_yaml":
        result = scenario_json_to_yaml(payload);
        break;
      case "import_csv":
        result = import_inventory_csv_json(payload);
        break;
      case "solve_full":
        result = solve_full_json(payload);
        break;
      case "analyze_loan":
        result = analyze_loan_json(payload);
        break;
      default:
        throw new Error(`Unknown worker op: ${op}`);
    }
    const parsed = op === "to_yaml" ? result : JSON.parse(result);
    self.postMessage({ id, ok: true, data: parsed });
  } catch (err) {
    self.postMessage({
      id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
