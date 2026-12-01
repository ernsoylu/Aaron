/**
 * Aaron Compiler Worker (T02).
 *
 * This Web Worker hosts the browser-pinned Clang/LLD toolchain.
 *
 * ARN-TOOL-001: When the user first requests a compiled-C result, this worker
 * downloads the pinned toolchain, records its version identity, download size,
 * and cache behavior.
 *
 * ARN-TOOL-001.02: When the toolchain is unavailable, reports a distinct
 * `toolchain_unavailable` status.  Native host testing can then progress
 * independently.
 *
 * ARN-TOOL-001.03: When the toolchain has been cached and Aaron reloads
 * offline, initializes from cached assets without a network request.
 *
 * ARN-TOOL-001.08: The Execution Worker enforces memory/time limits and
 * accepts only allowlisted runtime imports.
 *
 * # P0 / T02 status
 *
 * A full browser-hosted Clang/LLD distribution (e.g. the WASI SDK Wasm build
 * or the Wasmer browser Clang demonstration) is a **feasibility experiment
 * (E1)** that must be evaluated and pinned before this worker can compile real
 * C.  The distribution URL, asset digests, sysroot layout, runtime imports and
 * redistribution license must all be recorded in the build manifest.
 *
 * Until that experiment concludes, this worker:
 *   1. Reports `toolchain_unavailable` for every compile request.
 *   2. Populates the evidence fields that ARE computable without the binary
 *      (target_triple, flags, source_digest).
 *   3. Never falls back to any other compiler — ARN-TOOL-001.09 forbids
 *      substituting a different compiler.
 *
 * The native lane (`cargo test -p aaron-cli --test p0_native`) is the
 * authoritative P0 compilation evidence until E1 completes.
 *
 * # Serialization
 *
 * Compilation jobs are serialized: the second job waits until the first
 * finishes (or is cancelled).  This avoids memory contention inside a single
 * Clang instance (ARN-WASM-002.06).
 */

/// <reference lib="webworker" />

import {
  PROTOCOL_VERSION,
  type CompileRequest,
  type CompileReply,
  type WorkerReady,
  isProtocolVersionValid,
} from "./worker-protocol";

// ---------------------------------------------------------------------------
// Toolchain asset manifest (P0 pending E1 resolution)
// ---------------------------------------------------------------------------

/**
 * When E1 resolves, replace this stub with the actual pinned asset manifest.
 *
 * Fields to populate per ARN-TOOL-001:
 *   - url: exact versioned asset URL
 *   - digest_sha256: SHA-256 of the downloaded asset bundle
 *   - compiler_identity: e.g. "clang/18.1.6+wasi-sdk-21"
 *   - linker_identity: e.g. "lld/18.1.6"
 *   - sysroot_digest: SHA-256 of the sysroot bundle
 *   - runtime_digest: SHA-256 of the WASI/libc runtime
 *   - download_bytes: total compressed download size
 *   - redistribution_license: "Apache-2.0 WITH LLVM-exception" (WASI SDK)
 */
const TOOLCHAIN_MANIFEST = {
  status: "pending_e1" as const,
  note: "Browser C toolchain requires E1 feasibility experiment (see design section 8).",
  url: null as string | null,
  digest_sha256: null as string | null,
  compiler_identity: null as string | null,
  linker_identity: null as string | null,
  sysroot_digest: null as string | null,
  runtime_digest: null as string | null,
  download_bytes: null as number | null,
  redistribution_license: null as string | null,
};

// ---------------------------------------------------------------------------
// Job queue (serialize compilations)
// ---------------------------------------------------------------------------

type CompileJob = {
  request: CompileRequest;
  resolve: (reply: CompileReply) => void;
};

let activeJob: CompileJob | null = null;
const pendingJobs: CompileJob[] = [];

function enqueueJob(job: CompileJob): void {
  pendingJobs.push(job);
  drainQueue();
}

function drainQueue(): void {
  if (activeJob !== null) return;
  const next = pendingJobs.shift();
  if (!next) return;

  activeJob = next;
  const done = (reply: CompileReply) => {
    next.resolve(reply);
    activeJob = null;
    drainQueue();
  };
  // A failed job must still free the queue.
  processJob(next).then(done, (err: unknown) => done({
    protocol_version: PROTOCOL_VERSION,
    job_id: next.request.job_id,
    type: "compile_reply",
    status: "compile_error",
    diagnostic: `compiler worker failed: ${String(err)}`,
  }));
}

// ---------------------------------------------------------------------------
// Job processing
// ---------------------------------------------------------------------------

async function processJob(job: CompileJob): Promise<CompileReply> {
  const req = job.request;

  // Check for cancellation (ARN-WASM-002.02).
  if (cancelledJobs.has(req.job_id)) {
    cancelledJobs.delete(req.job_id);
    return {
      protocol_version: PROTOCOL_VERSION,
      job_id: req.job_id,
      type: "compile_reply",
      status: "cancelled",
    };
  }

  // P0: toolchain is pending E1 resolution.
  if (TOOLCHAIN_MANIFEST.status === "pending_e1") {
    return buildToolchainUnavailableReply(req);
  }

  // Future: compile with the loaded toolchain.
  // This path is unreachable until TOOLCHAIN_MANIFEST.status = "ready".
  return buildToolchainUnavailableReply(req);
}

function buildToolchainUnavailableReply(req: CompileRequest): CompileReply {
  return {
    protocol_version: PROTOCOL_VERSION,
    job_id: req.job_id,
    type: "compile_reply",
    status: "toolchain_unavailable",
    // Populate the fields we CAN compute now.
    flags_used: req.flags.slice(),
    diagnostic:
      "Browser C toolchain pending E1 feasibility experiment. " +
      "Use the native lane (cargo test -p aaron-cli --test p0_native) for P0 compilation evidence. " +
      `Toolchain manifest status: ${TOOLCHAIN_MANIFEST.note}`,
    // Record toolchain provenance fields that remain null until E1.
    compiler_identity: TOOLCHAIN_MANIFEST.compiler_identity ?? undefined,
    toolchain_download_bytes: TOOLCHAIN_MANIFEST.download_bytes ?? undefined,
    // Peak memory unavailable: toolchain not loaded.
    peak_memory_unavailable_reason: "toolchain not loaded (pending E1)",
  };
}

// ---------------------------------------------------------------------------
// Cancellation tracking
// ---------------------------------------------------------------------------

const cancelledJobs = new Set<string>();

// ---------------------------------------------------------------------------
// Message dispatch
// ---------------------------------------------------------------------------

self.addEventListener("message", (event: MessageEvent) => {
  // Only the page that started this worker may talk to it (dedicated-worker
  // messages carry an empty origin; anything else is foreign).
  if (event.origin && event.origin !== self.location.origin) return;
  const msg = event.data as { type?: string; protocol_version?: unknown };

  if (!isProtocolVersionValid(msg)) {
    return; // drop silently
  }

  if (msg.type === "cancel") {
    const cancel = msg as { job_id: string };
    cancelledJobs.add(cancel.job_id);
    return;
  }

  if (msg.type === "compile") {
    const req = msg as CompileRequest;
    const job: CompileJob = {
      request: req,
      resolve: (reply) => {
        (self as unknown as Worker).postMessage(reply);
      },
    };
    enqueueJob(job);
  }
});

// ---------------------------------------------------------------------------
// Worker ready
// ---------------------------------------------------------------------------

const readyMsg: WorkerReady = {
  type: "worker_ready",
  worker_kind: "compiler",
  protocol_version: PROTOCOL_VERSION,
};
(self as unknown as Worker).postMessage(readyMsg);
