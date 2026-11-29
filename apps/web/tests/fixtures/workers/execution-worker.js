/**
 * Aaron Execution Worker — test fixture (ES module).
 *
 * Browser-runnable version for Playwright E2E tests.  This worker is a
 * separately terminable boundary (ARN-WASM-002.02): the workspace can call
 * worker.terminate() to abort a running test module without affecting the
 * compiler cache or the editor.
 *
 * P0 scope: no compiled binary is available (compiler pending E1), so
 * execute requests return a "toolchain_unavailable" status.  The separation
 * and termination boundary are exercised by the test.
 *
 * Requirements: ARN-TOOL-001.08, ARN-WASM-002, ARN-WASM-002.02.
 */

const PROTOCOL_VERSION = 'aaron/1.0.0';

// ---------------------------------------------------------------------------
// Message handler
// ---------------------------------------------------------------------------

self.onmessage = function (e) {
  const msg = e.data;

  // ARN-WASM-002.07: protocol version guard.
  if (msg?.protocol_version !== PROTOCOL_VERSION) {
    return;
  }

  if (msg.type === 'execute') {
    // P0: no binary to execute (compiler not yet available).
    self.postMessage({
      protocol_version: PROTOCOL_VERSION,
      job_id: msg.job_id,
      type: 'execute_reply',
      status: 'toolchain_unavailable',
      vector_id: msg.vector_id ?? null,
    });
  }
};

// ---------------------------------------------------------------------------
// Worker ready
// ---------------------------------------------------------------------------

self.postMessage({
  type: 'worker_ready',
  worker_kind: 'execution',
  protocol_version: PROTOCOL_VERSION,
});
