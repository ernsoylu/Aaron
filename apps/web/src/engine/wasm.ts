/**
 * Typed access to the Rust engine compiled to Wasm (one lazy loader).
 *
 * Every export is JSON in / JSON out; errors come back as
 * `{ ok: false, error }`, never as exceptions.
 */

import type { Block, Connection, ScalarType } from "../schema/types";

type AaronWasm = typeof import("../../tests/fixtures/wasm/aaron_wasm.js");
let wasmModule: Promise<AaronWasm> | null = null;

export function loadWasm(): Promise<AaronWasm> {
  wasmModule ??= import("../../tests/fixtures/wasm/aaron_wasm.js").then(async (m) => {
    await m.default();
    return m;
  });
  wasmModule.catch(() => { wasmModule = null; }); // allow a retry if loading failed
  return wasmModule;
}

export type Result<T> = ({ ok: true } & T) | { ok: false; error: string };

/** Engine model: what the validator and generators take. */
export interface EngineModel {
  id: string;
  name: string;
  blocks: Block[];
  connections: Connection[];
}

/** JSON value of a signal: number, boolean, or "NaN" / "Infinity" / "-Infinity". */
export type SignalJson = number | boolean | string;

export interface Sample {
  tick: number;
  value: SignalJson;
}

/** A `.test` case as the engine reads it. */
export interface EngineCase {
  id: string;
  description?: string;
  tick_count: number;
  stimuli: Record<string, Sample[]>;
  expectations?: Record<string, Sample[]>;
  calibration_events?: { tick: number; changes: Record<string, SignalJson> }[];
}

export interface ModelInterface {
  inputs: { port_id: string; name: string; type: ScalarType }[];
  output: { signal_id: string; name: string; type: ScalarType };
  params: { param_id: string; name: string; type: ScalarType }[];
}

export interface CaseResult {
  case_id: string;
  verdict: "pass" | "fail" | "unassessed" | "error";
  first_failing_tick?: number;
  mismatches: { tick: number; expected: SignalJson; actual: SignalJson }[];
  actual: SignalJson[];
  assessed: number;
  error?: string;
}

async function call<T>(fn: (w: AaronWasm) => (json: string) => string, req: unknown): Promise<Result<T>> {
  try {
    const res = JSON.parse(fn(await loadWasm())(JSON.stringify(req)));
    return res.status === "ok" ? { ok: true, ...res } : { ok: false, error: String(res.error) };
  } catch (e) {
    return { ok: false, error: `Engine could not load: ${e}` };
  }
}

export const modelInterface = (model: EngineModel) =>
  call<ModelInterface>((w) => w.wasm_model_interface, { model });

export const simulate = (model: EngineModel, testCase: EngineCase, calibration: Record<string, SignalJson>) =>
  call<{ output_signal: string; outputs: SignalJson[] }>((w) => w.wasm_simulate, { model, case: testCase, calibration });

export const runSuite = (model: EngineModel, suite: unknown, calibration: Record<string, SignalJson>) =>
  call<{ suite_id: string; output_signal: string; cases: CaseResult[] }>((w) => w.wasm_run_suite, { model, suite, calibration });

export const generateP1 = (model: EngineModel) =>
  call<{ function_name: string; source: string; header: string }>(
    (w) => w.wasm_generate_p1_bundle,
    { protocol_version: "aaron/1.0.0", job_id: `gen-${Date.now()}`, model }
  );
