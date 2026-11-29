/**
 * Aaron Worker Protocol — versioned message schema for all inter-worker
 * communication (design section 2, ARN-WASM-002).
 *
 * Every message carries:
 * - `protocol_version`: must equal PROTOCOL_VERSION; recipients reject others.
 * - `job_id`:           stable opaque ID for correlation.
 * - `project_revision`: project revision at job submission; workers reject stale.
 * - `type`:             discriminator for message routing.
 *
 * T02 scope: Engine Worker (generate) + Compiler Worker (compile) messages.
 * Full scheduler, MIL, harness and scope messages are T05+.
 */

import type { Model, SemanticDigest } from "../schema/types";

// ---------------------------------------------------------------------------
// Version
// ---------------------------------------------------------------------------

export const PROTOCOL_VERSION = "aaron/1.0.0" as const;

// ---------------------------------------------------------------------------
// Shared base types
// ---------------------------------------------------------------------------

/** Common fields on every message (request or reply). */
export interface WorkerMessageBase {
  readonly protocol_version: typeof PROTOCOL_VERSION;
  readonly job_id: string;
}

// ---------------------------------------------------------------------------
// Engine Worker — Generate messages
// ---------------------------------------------------------------------------

/** Request sent to the Engine Worker to generate C source for a model. */
export interface GenerateRequest extends WorkerMessageBase {
  readonly type: "generate";
  readonly model: Model;
  /** Project revision for stale-reply detection. */
  readonly project_revision: string;
}

/** Successful generate reply. */
export interface GenerateReplyOk extends WorkerMessageBase {
  readonly type: "generate_ok";
  readonly function_name: string;
  readonly source: string;
  readonly header: string;
  readonly source_digest: SemanticDigest;
  readonly header_digest: SemanticDigest;
}

/** Failed generate reply. */
export interface GenerateReplyError extends WorkerMessageBase {
  readonly type: "generate_error";
  readonly error: string;
  /** Model element ID pointing to the error location, if available. */
  readonly model_location?: string;
}

export type GenerateReply = GenerateReplyOk | GenerateReplyError;

// ---------------------------------------------------------------------------
// Compiler Worker — Compile messages
// ---------------------------------------------------------------------------

/**
 * Compilation status reported by the Compiler Worker.
 *
 * - `ok`:                     Binary produced.
 * - `compile_error`:          Source compiled but had errors (exit non-zero).
 * - `toolchain_unavailable`:  Toolchain not loaded / offline.
 * - `timeout`:                Compile exceeded the allowed budget.
 * - `resource_limit`:         Memory budget exceeded.
 * - `cancelled`:              Job was cancelled before starting.
 */
export type CompileStatus =
  | "ok"
  | "compile_error"
  | "toolchain_unavailable"
  | "timeout"
  | "resource_limit"
  | "cancelled";

/** Request sent to the Compiler Worker to compile generated C. */
export interface CompileRequest extends WorkerMessageBase {
  readonly type: "compile";
  readonly function_name: string;
  readonly source: string;
  readonly header: string;
  readonly source_digest: SemanticDigest;
  /** Target triple, e.g. "wasm32-unknown-unknown" or "native". */
  readonly target_triple: string;
  /** Explicit compiler flags. */
  readonly flags: readonly string[];
  readonly project_revision: string;
}

/** Compiler Worker reply. */
export interface CompileReply extends WorkerMessageBase {
  readonly type: "compile_reply";
  readonly status: CompileStatus;
  /**
   * Binary digest when status = "ok".
   * Computed over the exact compiled artifact bytes.
   */
  readonly binary_digest?: SemanticDigest;
  /** Compiler identity, e.g. "clang/18.1.6". */
  readonly compiler_identity?: string;
  /** Compiler and linker flags used. */
  readonly flags_used?: readonly string[];
  /** Diagnostic text from the compiler on error. */
  readonly diagnostic?: string;
  /** Cold compile time in milliseconds (may be absent if not measurable). */
  readonly compile_ms?: number;
  /** Peak memory in bytes (may be absent if not measurable). */
  readonly peak_memory_bytes?: number;
  /** Reason peak memory was not measurable (if absent). */
  readonly peak_memory_unavailable_reason?: string;
  /** Download size of the toolchain assets in bytes. */
  readonly toolchain_download_bytes?: number;
}

// ---------------------------------------------------------------------------
// Execution Worker — Execute messages
// ---------------------------------------------------------------------------

export type ExecuteStatus =
  | "pass"
  | "fail"
  | "timeout"
  | "crash"
  | "resource_limit"
  | "cancelled";

/** Request to execute a compiled test harness. */
export interface ExecuteRequest extends WorkerMessageBase {
  readonly type: "execute";
  /** Binary digest from CompileReply — used for cache matching. */
  readonly binary_digest: SemanticDigest;
  /** Serialized inputs (typed JSON). */
  readonly inputs: Record<string, unknown>;
  /** Expected outputs for oracle comparison. */
  readonly expected: Record<string, unknown>;
  /** Tick at which the wrong-expectation failure must be detected. */
  readonly must_fail_at_tick?: string;
  readonly project_revision: string;
}

/** Execution reply. */
export interface ExecuteReply extends WorkerMessageBase {
  readonly type: "execute_reply";
  readonly status: ExecuteStatus;
  /** Test vector ID. */
  readonly vector_id?: string;
  /** Actual output values. */
  readonly actual?: Record<string, unknown>;
  /** First failing tick (if status = "fail"). */
  readonly first_fail_tick?: string;
  /** Wall-time in milliseconds (not included in Run_Fingerprint). */
  readonly run_ms?: number;
}

// ---------------------------------------------------------------------------
// Worker status / lifecycle messages
// ---------------------------------------------------------------------------

/** Sent by a worker on initialization to report its identity. */
export interface WorkerReady {
  readonly type: "worker_ready";
  readonly worker_kind: "engine" | "compiler" | "execution";
  readonly engine_version?: string;
  readonly protocol_version: typeof PROTOCOL_VERSION;
}

/** Sent by the workspace to cancel a running job. */
export interface CancelJob {
  readonly type: "cancel";
  readonly job_id: string;
}

/** All inbound messages a worker may receive. */
export type WorkerInboundMessage =
  | GenerateRequest
  | CompileRequest
  | ExecuteRequest
  | CancelJob;

/** All outbound messages a worker may send. */
export type WorkerOutboundMessage =
  | GenerateReply
  | CompileReply
  | ExecuteReply
  | WorkerReady;

// ---------------------------------------------------------------------------
// Type guard helpers
// ---------------------------------------------------------------------------

export function isProtocolVersionValid(
  msg: { protocol_version?: unknown }
): boolean {
  return msg.protocol_version === PROTOCOL_VERSION;
}

export function isGenerateReplyOk(
  reply: GenerateReply
): reply is GenerateReplyOk {
  return reply.type === "generate_ok";
}

export function isCompileOk(reply: CompileReply): boolean {
  return reply.status === "ok";
}
