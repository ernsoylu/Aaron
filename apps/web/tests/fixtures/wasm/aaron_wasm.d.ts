/* tslint:disable */
/* eslint-disable */

/**
 * Return the engine version for host identification (ARN-WASM-001.03).
 */
export function wasm_engine_version(): string;

/**
 * Browser-callable wrapper: JSON in, JSON out.
 */
export function wasm_generate_bundle(request_json: string): string;

/**
 * P1 generator: browser-callable wrapper.
 */
export function wasm_generate_p1_bundle(request_json: string): string;

/**
 * Function interface (inputs, output, calibration parameters) of a model.
 */
export function wasm_model_interface(request_json: string): string;

/**
 * Run a `.test` suite on the MIL interpreter.
 */
export function wasm_run_suite(request_json: string): string;

/**
 * Run one stimulus case on the MIL interpreter and return the output trace.
 */
export function wasm_simulate(request_json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly wasm_engine_version: () => [number, number];
    readonly wasm_generate_bundle: (a: number, b: number) => [number, number];
    readonly wasm_generate_p1_bundle: (a: number, b: number) => [number, number];
    readonly wasm_model_interface: (a: number, b: number) => [number, number];
    readonly wasm_run_suite: (a: number, b: number) => [number, number];
    readonly wasm_simulate: (a: number, b: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
