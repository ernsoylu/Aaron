/**
 * Aaron Hang Worker — test fixture for watchdog testing (T03, F02).
 *
 * This worker reports itself as ready but deliberately does NOT reply to any
 * job message.  The host's watchdog timer should detect the non-response,
 * terminate this worker and create a fresh replacement worker.
 *
 * Requirements: ARN-WASM-002.04, ARN-WASM-002.08.
 */

const PROTOCOL_VERSION = 'aaron/1.0.0';

self.onmessage = function(e) {
  const msg = e.data;
  if (msg?.protocol_version !== PROTOCOL_VERSION) return;
  // Intentionally do not reply to any job messages — simulates a hung worker.
  // The host watchdog should fire and terminate this worker.
};

// Report ready so the host can verify the worker loaded correctly.
self.postMessage({
  type:             'worker_ready',
  worker_kind:      'hang',
  protocol_version: PROTOCOL_VERSION,
});
