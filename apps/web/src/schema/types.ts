/**
 * TypeScript mirrors of the Rust `aaron-core` schema types.
 * Schema version: `aaron/1.0.0`
 *
 * Keep in sync with `crates/aaron-core/src/schema/types.rs` and
 * `crates/aaron-core/src/schema/fingerprint.rs`.
 * Drift is detected by `npm run check:schema`.
 */

// ---------------------------------------------------------------------------
// Schema version
// ---------------------------------------------------------------------------

export const SCHEMA_VERSION = "aaron/1.0.0" as const;

// ---------------------------------------------------------------------------
// Primitives
// ---------------------------------------------------------------------------

/** A stable, opaque non-empty string identifier for any model entity. */
export type StableId = string;

/**
 * BigInt-safe tick counter stored as a decimal string.
 * Always a non-negative integer encoded as `/^[0-9]+$/`.
 * Use `BigInt(tickCount)` in JavaScript for arithmetic.
 */
export type TickCount = string;

// ---------------------------------------------------------------------------
// Scalar types (P1)
// ---------------------------------------------------------------------------

/** Every scalar signal/parameter type, in Rust `ScalarType` declaration order. */
export const SCALAR_TYPES = [
  "bool", "i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64", "f32", "f64",
] as const;

/** Scalar signal and parameter types. Maps to Rust `ScalarType`. */
export type ScalarType = (typeof SCALAR_TYPES)[number];

// ---------------------------------------------------------------------------
// Port descriptor
// ---------------------------------------------------------------------------

/** Direction of a block port. */
export type PortDirection = "in" | "out";

/** Describes a single port on a block instance. */
export interface PortDescriptor {
  id: StableId;
  name: string;
  direction: PortDirection;
  signal_type: ScalarType;
  /**
   * For input ports: `true` if a change here propagates to an output within
   * the same tick. Used for cycle detection. Ignored on output ports.
   */
  direct_feedthrough: boolean;
}

// ---------------------------------------------------------------------------
// Block kinds (P1 palette)
// ---------------------------------------------------------------------------

/** P1 block kinds. Maps to Rust `BlockKind`. */
export type BlockKind =
  | "inport"
  | "outport"
  | "constant"
  | "parameter"
  | "add"
  | "subtract"
  | "saturation"
  | "cast"
  | "bool_and"
  | "bool_or"
  | "bool_not"
  | "compare"
  | "switch"
  | "bitwise_and"
  | "unit_delay"
  | "probe"
  // Library blocks (Rust `library.rs`)
  | "ground"
  | "terminator"
  | "product"
  | "divide"
  | "gain"
  | "unary_minus"
  | "abs"
  | "sign"
  | "min_max"
  | "dead_zone"
  | "modulo"
  | "saturation_dynamic"
  | "rounding"
  | "logical"
  | "bitwise"
  | "bit_not"
  | "shift"
  | "interval"
  | "delay"
  | "detect"
  | "counter"
  | "relay"
  | "rate_limiter"
  | "discrete_integrator"
  | "low_pass"
  | "conditional_hold"
  | "pid"
  | "lookup_1d";

// ---------------------------------------------------------------------------
// Block instance
// ---------------------------------------------------------------------------

/** A block instance in a model graph. */
export interface Block {
  id: StableId;
  kind: BlockKind;
  name: string;
  ports: PortDescriptor[];
  parameters: Record<string, unknown>;
}

// ---------------------------------------------------------------------------
// Connection
// ---------------------------------------------------------------------------

/**
 * A directed wire between an output port and an input port.
 * Multiple connections from the same output implement fan-out.
 * Each input port has at most one writer.
 */
export interface Connection {
  id: StableId;
  from_port: StableId;
  to_port: StableId;
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

/**
 * A validated function graph.
 * `blocks` and `connections` are semantically unordered; sorted by `id` in
 * canonical JSON.
 */
export interface Model {
  id: StableId;
  name: string;
  blocks: Block[];
  connections: Connection[];
}

// ---------------------------------------------------------------------------
// Project manifest
// ---------------------------------------------------------------------------

/** Top-level project manifest (`manifest.json` within the archive). */
export interface ProjectManifest {
  schema_version: string;
  project_id: StableId;
  document_revision: string;
  entry_function: StableId | null;
  created_at: string;
}

// ---------------------------------------------------------------------------
// Task configuration record
// ---------------------------------------------------------------------------

/** A periodic task declared in the project document. */
export interface TaskConfigRecord {
  id: StableId;
  name: string;
  /** Period in integer microseconds. Must be > 0. */
  period_us: number;
  /** Phase offset in microseconds. Must be in [0, period_us). */
  offset_us: number;
}

// ---------------------------------------------------------------------------
// Dictionary — full P1 types (T06)
// ---------------------------------------------------------------------------

/**
 * Full P1 dictionary entry: scalar signal/parameter with units, scaling,
 * initial value, tunability flag and C symbol mapping.
 *
 * New optional fields added in T06. When deserialising older documents that
 * lack these fields, they should be treated as `undefined` / `false`.
 */
export interface DictionaryEntry {
  id: StableId;
  name: string;
  signal_type: ScalarType;
  /** Scale factor as an exact decimal string (e.g. `"0.1"`). `undefined` = 1. */
  scale?: string;
  /** Bias as an exact decimal string (e.g. `"0.0"`). `undefined` = 0. */
  bias?: string;
  /** Physical unit label for display (e.g. `"°C"`). */
  units?: string;
  /** Initial raw value as a JSON number (i16/u8) or boolean. */
  initial_value?: number | boolean;
  /** True if this entry can be overridden at runtime. */
  tunable?: boolean;
  /** C symbol name override. `undefined` means use `name`. */
  c_symbol?: string;
  /** Data class (Simulink-style): tunable parameter, signal or constant. Default parameter. */
  class?: "parameter" | "signal" | "constant";
  /** Design range (raw units); a value outside it is flagged, never clamped. */
  min?: number;
  max?: number;
  /** Free-text description. */
  description?: string;
}

// ---------------------------------------------------------------------------
// Test vector
// ---------------------------------------------------------------------------

/** A single signal sample at a tick. */
export interface SignalSample {
  tick: TickCount;
  value: number | boolean;
}

/** A test vector pairing inputs with expected outputs. */
export interface TestVector {
  id: StableId;
  description: string;
  inputs: Record<StableId, SignalSample>;
  expected: Record<StableId, SignalSample>;
  must_pass: boolean;
  must_fail_at_tick?: TickCount;
}

// ---------------------------------------------------------------------------
// Project document
// ---------------------------------------------------------------------------

/** Full project document combining all archive entries. */
export interface ProjectDocument {
  manifest: ProjectManifest;
  models: Model[];
  dictionaries: DictionaryEntry[];
  /** Periodic tasks (P1: exactly one 10 ms task). */
  tasks: TaskConfigRecord[];
  test_suites: unknown[];
  configs: unknown[];
  /** Layout data — excluded from semantic identity. */
  layout?: unknown;
}

// ---------------------------------------------------------------------------
// Fingerprint types
// ---------------------------------------------------------------------------

/** Execution backend for a test run. */
export type RunBackend = "mil" | "sil";

/** A SHA-256 hex digest over a versioned canonical manifest. */
export interface SemanticDigest {
  algorithm: "sha256";
  hex: string;
}

/**
 * Build_Fingerprint: SHA-256 over all compilation inputs.
 * Available before compilation. A source digest alone is NOT a build fingerprint.
 */
export interface BuildFingerprint {
  schema_version: string;
  source_digest: SemanticDigest | null;
  harness_digest: SemanticDigest | null;
  adapter_digest: SemanticDigest | null;
  compiler_identity: string | null;
  linker_identity: string | null;
  sysroot_digest: SemanticDigest | null;
  runtime_digest: SemanticDigest | null;
  target_triple: string | null;
  flags: string[];
}

/** Run_Fingerprint: uniquely identifies a test execution. */
export interface RunFingerprint {
  schema_version: string;
  build_or_semantic_digest: SemanticDigest | null;
  backend: RunBackend;
  initial_state_digest: SemanticDigest | null;
  vector_digest: SemanticDigest | null;
  calibration_revision: string | null;
  oracle_revision: string | null;
}

// ---------------------------------------------------------------------------
// F01 fixture types
// ---------------------------------------------------------------------------

/** The F01 `real-c-pipeline` fixture document. */
export interface F01FixtureDocument {
  fixture_id: "f01-real-c-pipeline";
  description: string;
  manifest: ProjectManifest;
  model: Model;
  test_vectors: TestVector[];
  /** Correct result: `a - (b - c) = 10 - (7 - 2) = 5`. */
  expected_result: number;
  /** Wrong result if the emitter reassociates: `(a - b) - c = 1`. */
  wrong_result_from_reassociation: number;
}
