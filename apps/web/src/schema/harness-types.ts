/**
 * T08 — Harness lifecycle, oracle verdicts and trace transport.
 *
 * TypeScript mirrors of the Rust `aaron-core` harness types.
 * Keep in sync with `crates/aaron-core/src/harness/mod.rs` and
 * `crates/aaron-core/src/harness/scope.rs`.
 *
 * Requirements: ARN-TEST-001..005, ARN-TRACE-001, ARN-DICT-001,
 *               ARN-SIM-002, ARN-SCOPE-002, ARN-STATE-001.
 */

import type { ScalarType, StableId, TickCount } from "./types";

// ---------------------------------------------------------------------------
// Stimulus and calibration event types
// ---------------------------------------------------------------------------

/**
 * A single stimulus sample at a specific base tick.
 * Used in both stimuli (inputs) and expectations (outputs).
 */
export interface StimulusEntry {
  /** Base tick index (0-based). */
  tick: number;
  /** Typed signal value. P1: number for i16/u8, boolean for bool. */
  value: number | boolean;
}

/**
 * A calibration change event applied before a specific tick.
 * Maps calibration parameter IDs to new values.
 */
export interface CalibrationEvent {
  /** Tick at which changes are applied (before that tick evaluates). */
  tick: number;
  /** param_id → new raw value. */
  changes: Record<StableId, number | boolean>;
}

// ---------------------------------------------------------------------------
// Authored test case
// ---------------------------------------------------------------------------

/**
 * An independently authored test case.
 *
 * Rules (design section 7):
 * - Each case gets fresh state (new SimState).
 * - Stimuli are sparse; ZOH fills gaps.
 * - Missing expectations → Unassessed.
 * - Missing initial inputs (no entry at tick 0) → StructuralFailure.
 */
export interface AuthoredCase {
  id: StableId;
  description: string;
  /**
   * Stimuli per input port ID (output port of Inport blocks).
   * At least one entry per input at tick 0.
   */
  stimuli: Record<StableId, StimulusEntry[]>;
  /** Calibration changes applied before specific ticks. */
  calibration_events: CalibrationEvent[];
  /**
   * Expected output values per output signal ID.
   * Missing → Unassessed.
   */
  expectations: Record<StableId, StimulusEntry[]>;
  /** Number of base ticks to run. */
  tick_count: number;
}

// ---------------------------------------------------------------------------
// Test suite
// ---------------------------------------------------------------------------

/** A collection of independently authored test cases. */
export interface TestSuite {
  id: StableId;
  description: string;
  /**
   * Monotonically increasing revision that changes whenever any expected
   * value is modified. Changes the Run_Fingerprint for all cases.
   */
  oracle_revision: string;
  cases: AuthoredCase[];
}

// ---------------------------------------------------------------------------
// Harness descriptor and port bindings
// ---------------------------------------------------------------------------

/** The binding status of a port ID in a harness descriptor. */
export type BindingStatus =
  | { kind: "valid" }
  | {
      kind: "needs_repair";
      authored_type: ScalarType;
      reason: string;
    };

/** Maps a stable port ID to a field name and binding status. */
export interface PortBinding {
  /** Stable port ID as it appears in test expectations/stimuli. */
  port_id: StableId;
  /** Human-readable field name from the current function interface. */
  field_name: string;
  status: BindingStatus;
}

/**
 * Describes the mapping from stable port IDs to function interface fields.
 *
 * Generated alongside every successful function bundle. When the signature
 * changes, `rebuildBindings` is called: renames preserve bindings (same
 * port ID, new field name); removals/retypes mark `needs_repair` while
 * retaining all authored values (ARN-CGEN-002.10, ARN-TEST-002.10).
 */
export interface HarnessDescriptor {
  function_name: string;
  bindings: PortBinding[];
}

// ---------------------------------------------------------------------------
// Verdict and assessment types
// ---------------------------------------------------------------------------

/** Which backend produced this verdict. */
export type BackendLabel = "mil" | "compiled_c";

/** A single sample mismatch: expected vs actual at a specific tick. */
export interface SampleMismatch {
  tick: number;
  port_id: StableId;
  expected: number | boolean;
  actual: number | boolean;
}

/**
 * The assessment outcome for a single case on one backend.
 * Separated from ExecutionOutcome per design section 7.
 */
export type AssessmentVerdict =
  | { kind: "pass" }
  | {
      kind: "fail";
      mismatches: SampleMismatch[];
      first_mismatch_tick: number;
      last_mismatch_tick: number;
      mismatch_count: number;
    }
  | { kind: "unassessed" }
  | { kind: "needs_repair" };

/** Execution outcome (independent of assessment). */
export type ExecutionOutcome =
  | { kind: "completed" }
  | { kind: "structural_failure"; reason: string }
  | { kind: "compile_failed"; diagnostic: string }
  | { kind: "timeout" }
  | { kind: "crash" }
  | { kind: "resource_limit" }
  | { kind: "cancelled" };

/** Full verdict for a single test case on a single backend. */
export interface CaseVerdict {
  case_id: StableId;
  backend: BackendLabel;
  execution: ExecutionOutcome;
  assessment: AssessmentVerdict;
  /** Ticks on which an expectation was provided and compared. */
  total_assessed: number;
  /** Ticks where no expectation was provided. */
  total_unassessed: number;
}

/** Overall verdict for a test suite on one backend. */
export type SuiteOverallVerdict =
  | { kind: "complete_pass" }
  | { kind: "has_failures"; fail_count: number }
  | { kind: "no_cases" }
  | { kind: "all_unassessed" };

/** Full result for a test suite run on a single backend. */
export interface SuiteResult {
  suite_id: StableId;
  backend: BackendLabel;
  verdicts: CaseVerdict[];
  overall: SuiteOverallVerdict;
}

// ---------------------------------------------------------------------------
// Run fingerprint and cached result
// ---------------------------------------------------------------------------

/**
 * SHA-256 hex digest computed from a `RunFingerprint` payload.
 * This is the opaque identifier used as a cache key (ARN-TEST-001.02).
 * The full payload definition is in `types.ts` as `RunFingerprint`.
 */
export type RunFingerprintHex = string;

/**
 * A cached case verdict keyed by its Run_Fingerprint hex digest.
 *
 * Cache/rerun rules (design section 1):
 * - Runtime calibration changes rerun (new Run_Fingerprint) without recompile.
 * - Harness/target/flag changes recompile (new Build_Fingerprint).
 * - Cache results only when complete Run_Fingerprint matches.
 */
export interface CachedResult {
  /** Hex-encoded SHA-256 of the full Run_Fingerprint payload. */
  fingerprint_hex: RunFingerprintHex;
  verdict: CaseVerdict;
  /** True when run inputs changed since caching (stale label). */
  is_stale: boolean;
}

// ---------------------------------------------------------------------------
// Scope chunk transport (ARN-SCOPE-002)
// ---------------------------------------------------------------------------

/** The native kind of a scope signal (same set as the scalar types). */
export type SignalKind = ScalarType;

/**
 * Maximum scope chunk size in bytes (64 KiB).
 * Matches `SCOPE_CHUNK_MAX_BYTES` in `harness/scope.rs`.
 */
export const SCOPE_CHUNK_MAX_BYTES = 64 * 1024;

/**
 * Maximum queued transferable data (4 MiB).
 * Matches `SCOPE_QUEUE_MAX_BYTES` in `harness/scope.rs`.
 */
export const SCOPE_QUEUE_MAX_BYTES = 4 * 1024 * 1024;

/** Metadata for a scope chunk. */
export interface ScopeChunkMeta {
  /** Run revision (from CalibrationSnapshot or run identity). */
  run_revision: string;
  /** Signal identifier (stable port ID or probe ID). */
  signal_id: StableId;
  /** Chunk sequence number within this signal's run (0-based). */
  sequence: number;
  /** Tick index of the first sample in this chunk. */
  start_tick: number;
  /** Native signal type for correct decoding. */
  signal_kind: SignalKind;
}

/**
 * A bounded scope chunk carrying typed signal samples.
 *
 * Samples are `[tick, value]` pairs. Tick indices are consecutive within
 * and across chunks (no gaps, no duplicates).
 *
 * Booleans are encoded as 0/1 (not raw JS booleans) to match the
 * "canonical bytes 0/1" transport requirement (design section 7).
 */
export interface ScopeChunk {
  meta: ScopeChunkMeta;
  /**
   * Samples: each element is `[tick_index, encoded_value]`.
   * - Bool: encoded as 0 or 1.
   * - I16: signed integer.
   * - U8: unsigned integer.
   */
  samples: [number, number][];
}

// ---------------------------------------------------------------------------
// Worker protocol extensions for T08 (harness runner and scope delivery)
// ---------------------------------------------------------------------------

/**
 * Request to run a test suite against the MIL interpreter.
 * Sent to the Engine Worker.
 */
export interface RunSuiteRequest {
  readonly type: "run_suite";
  readonly protocol_version: "aaron/1.0.0";
  readonly job_id: string;
  readonly project_revision: string;
  readonly suite: TestSuite;
  readonly calibration_revision: string;
  /** Canonical MIL engine/semantic digest (for Run_Fingerprint). */
  readonly semantic_digest: string;
}

/** Verdict status for a completed suite run. */
export type SuiteRunStatus =
  | "complete_pass"
  | "has_failures"
  | "no_cases"
  | "all_unassessed"
  | "structural_failure"
  | "cancelled";

/** Reply from the Engine Worker after running a suite. */
export interface RunSuiteReply {
  readonly type: "run_suite_reply";
  readonly protocol_version: "aaron/1.0.0";
  readonly job_id: string;
  readonly status: SuiteRunStatus;
  readonly result: SuiteResult | null;
  /** Hex-encoded SHA-256 of the Run_Fingerprint payload for this run. */
  readonly run_fingerprint_hex: string | null;
  readonly error?: string;
}

/**
 * A scope chunk delivery message from the Simulation Worker.
 * Uses transferable ownership (ArrayBuffer) in browser environments.
 */
export interface ScopeChunkMessage {
  readonly type: "scope_chunk";
  readonly job_id: string;
  readonly chunk: ScopeChunk;
}

/**
 * Backpressure notification: scope queue is full.
 * The Simulation Worker pauses sample production until the UI acknowledges.
 */
export interface ScopeBackpressure {
  readonly type: "scope_backpressure";
  readonly job_id: string;
  /** Approximate queued bytes when backpressure triggered. */
  readonly queued_bytes: number;
}

/**
 * Acknowledge receipt of scope chunks, releasing backpressure.
 * Sent from UI to Simulation Worker.
 */
export interface ScopeAcknowledge {
  readonly type: "scope_ack";
  readonly job_id: string;
  /** Last sequence number received for the given signal. */
  readonly up_to_sequence: number;
  readonly signal_id: string;
}
