/**
 * Aaron Execution Worker T03 — enhanced test fixture (ES module).
 *
 * Extends the T02 baseline with:
 *   - Runtime import allowlist (ARN-TOOL-001.08)
 *   - Binary digest verification / corrupt-binary rejection (ARN-TEST-001.02)
 *   - Execution timeout simulation (ARN-WASM-002.02, ARN-TOOL-001.08)
 *   - Distinct status codes:
 *       corrupt_binary / disallowed_imports / execution_timeout / toolchain_unavailable
 *
 * Requirements: ARN-TOOL-001.08, ARN-WASM-002, ARN-WASM-002.02.
 */

const PROTOCOL_VERSION = 'aaron/1.0.0';

// ─── Allowed runtime imports for compiled test modules ────────────────────────
// ARN-TOOL-001.08: "accept only allowlisted runtime imports and expose no
// project storage or network capabilities to the module."
const ALLOWED_IMPORTS = new Set([
  'wasi_snapshot_preview1.proc_exit',
  'wasi_snapshot_preview1.fd_write',
  'env.__assert_fail',
  'env.printf',
  'env.putchar',
  'env.puts',
  'env.fflush',
]);

// ─── SHA-256 (Web Crypto) ─────────────────────────────────────────────────────

async function sha256hex(bytes) {
  const buf = await crypto.subtle.digest('SHA-256', bytes instanceof ArrayBuffer ? bytes : new Uint8Array(bytes).buffer);
  return Array.from(new Uint8Array(buf))
    .map(b => b.toString(16).padStart(2, '0'))
    .join('');
}

// ─── Message handler ──────────────────────────────────────────────────────────

self.onmessage = async function(e) {
  const msg = e.data;

  // ARN-WASM-002.07: protocol version guard.
  if (msg?.protocol_version !== PROTOCOL_VERSION) return;

  // ── Import allowlist query ────────────────────────────────────────────────
  if (msg.type === 'check_imports') {
    const requested  = msg.imports ?? [];
    const disallowed = requested.filter(i => !ALLOWED_IMPORTS.has(i));
    self.postMessage({
      protocol_version:   PROTOCOL_VERSION,
      job_id:             msg.job_id,
      type:               'import_check_reply',
      allowed:            disallowed.length === 0,
      disallowed_imports: disallowed,
      allowed_imports:    Array.from(ALLOWED_IMPORTS),
    });
    return;
  }

  // ── Execute request ───────────────────────────────────────────────────────
  if (msg.type === 'execute') {

    // 1. Import allowlist enforcement.
    const imports    = msg.imports ?? [];
    const disallowed = imports.filter(i => !ALLOWED_IMPORTS.has(i));
    if (disallowed.length > 0) {
      self.postMessage({
        protocol_version:   PROTOCOL_VERSION,
        job_id:             msg.job_id,
        type:               'execute_reply',
        status:             'disallowed_imports',
        disallowed_imports: disallowed,
        vector_id:          msg.vector_id ?? null,
      });
      return;
    }

    // 2. Binary digest verification (corrupt-binary rejection, ARN-TEST-001.02).
    if (msg.binary_bytes !== undefined && msg.expected_binary_digest) {
      const bytes  = msg.binary_bytes instanceof ArrayBuffer
        ? msg.binary_bytes
        : new Uint8Array(msg.binary_bytes).buffer;
      const actual = await sha256hex(bytes);
      if (actual !== msg.expected_binary_digest) {
        self.postMessage({
          protocol_version: PROTOCOL_VERSION,
          job_id:           msg.job_id,
          type:             'execute_reply',
          status:           'corrupt_binary',
          expected_digest:  msg.expected_binary_digest,
          actual_digest:    actual,
          vector_id:        msg.vector_id ?? null,
        });
        return;
      }
    }

    // 3. Execution timeout simulation.
    const exec_timeout_ms = msg.exec_timeout_ms ?? 10_000;
    if (msg.simulate_timeout) {
      await new Promise(r => setTimeout(r, exec_timeout_ms + 50));
      self.postMessage({
        protocol_version: PROTOCOL_VERSION,
        job_id:           msg.job_id,
        type:             'execute_reply',
        status:           'execution_timeout',
        limit_ms:         exec_timeout_ms,
        vector_id:        msg.vector_id ?? null,
      });
      return;
    }

    // 4. Default: compiler not yet available (E1 pending).
    self.postMessage({
      protocol_version: PROTOCOL_VERSION,
      job_id:           msg.job_id,
      type:             'execute_reply',
      status:           'toolchain_unavailable',
      vector_id:        msg.vector_id ?? null,
    });
  }
};

// ─── Ready ────────────────────────────────────────────────────────────────────

self.postMessage({
  type:             'worker_ready',
  worker_kind:      'execution',
  protocol_version: PROTOCOL_VERSION,
});
