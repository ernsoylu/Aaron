/**
 * Aaron Compiler Worker — test fixture (ES module).
 *
 * Browser-runnable version of src/workers/compiler-worker.ts for Playwright
 * E2E tests.  The browser Clang/LLD toolchain is pending E1 feasibility
 * experiment; this worker reports toolchain_unavailable for every compile
 * request (ARN-TOOL-001.02).
 *
 * Requirements: ARN-TOOL-001, ARN-WASM-002, ARN-WASM-002.06.
 */

const PROTOCOL_VERSION = 'aaron/1.0.0';

// ---------------------------------------------------------------------------
// Job queue — serialize compilations (ARN-WASM-002.06)
// ---------------------------------------------------------------------------

let activeJob = null;
const pendingJobs = [];
const cancelledJobs = new Set();

function enqueueJob(job) {
  pendingJobs.push(job);
  drainQueue();
}

function drainQueue() {
  if (activeJob !== null) return;
  const next = pendingJobs.shift();
  if (!next) return;
  activeJob = next;
  const done = (reply) => {
    self.postMessage(reply);
    activeJob = null;
    drainQueue();
  };
  // A failed job must still free the queue.
  processJob(next).then(done, (err) => done({
    protocol_version: PROTOCOL_VERSION,
    job_id: next.request.job_id,
    type: 'compile_reply',
    status: 'compile_error',
    diagnostic: `compiler worker failed: ${String(err)}`,
  }));
}

async function processJob(job) {
  const req = job.request;

  // Check cancellation (ARN-WASM-002.02).
  if (cancelledJobs.has(req.job_id)) {
    cancelledJobs.delete(req.job_id);
    return {
      protocol_version: PROTOCOL_VERSION,
      job_id: req.job_id,
      type: 'compile_reply',
      status: 'cancelled',
    };
  }

  // E1 pending — report toolchain_unavailable (ARN-TOOL-001.02).
  return {
    protocol_version: PROTOCOL_VERSION,
    job_id: req.job_id,
    type: 'compile_reply',
    status: 'toolchain_unavailable',
    target_triple: req.target_triple ?? 'wasm32-unknown-unknown',
    flags_used: req.flags ?? [],
    diagnostic:
      'Browser C toolchain pending E1 feasibility experiment. ' +
      'Native lane (p0_native test) is the authoritative P0 compilation evidence.',
    // Peak memory unavailable: toolchain not loaded.
    peak_memory_unavailable_reason: 'toolchain not loaded (pending E1)',
  };
}

// ---------------------------------------------------------------------------
// Message handler
// ---------------------------------------------------------------------------

self.onmessage = function (e) {
  const msg = e.data;

  // ARN-WASM-002.07: protocol version guard.
  if (msg?.protocol_version !== PROTOCOL_VERSION) {
    return;
  }

  if (msg.type === 'cancel') {
    cancelledJobs.add(msg.job_id);
    return;
  }

  if (msg.type === 'compile') {
    enqueueJob({ request: msg });
  }
};

// ---------------------------------------------------------------------------
// Worker ready
// ---------------------------------------------------------------------------

self.postMessage({
  type: 'worker_ready',
  worker_kind: 'compiler',
  protocol_version: PROTOCOL_VERSION,
});
