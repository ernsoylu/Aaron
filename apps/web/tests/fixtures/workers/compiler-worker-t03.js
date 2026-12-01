/**
 * Aaron Compiler Worker T03 — enhanced test fixture (ES module).
 *
 * Extends the T02 baseline with:
 *   - In-memory Build_Fingerprint artifact cache (ARN-TEST-001.02)
 *   - Stale project-revision rejection (ARN-WASM-002.07)
 *   - Simulation mode: pretend to compile for cache/offline testing (F03)
 *   - Crash and hang simulation for lifecycle testing (F02)
 *   - Distinct status codes:
 *       compile_ok / compile_ok_cached / compile_failed /
 *       toolchain_unavailable / asset_unavailable / stale_revision / cancelled
 *
 * Requirements: ARN-WASM-002, ARN-TOOL-001, ARN-TEST-001.
 */

const PROTOCOL_VERSION = 'aaron/1.0.0';

// ─── State ────────────────────────────────────────────────────────────────────

/** In-memory artifact cache: build_fingerprint_hex → cached artifact entry. */
const artifactCache = new Map();

/** Last successful artifact delivered to this worker's caller (host-preserved). */
let lastSuccessfulArtifact = null;

/**
 * Highest project revision seen.  Requests with a numeric revision smaller
 * than this are rejected as stale (ARN-WASM-002.07).
 */
let highestRevision = -1;

// Mode flags configurable via 'set_mode' message.
let simulationMode     = false; // pretend to compile
let assetsAvailable    = true;  // simulate asset cache state
let injectCompileError = false; // simulation: inject a compile-failed
let simulatedDelayMs   = 0;     // extra delay (ms) before replying

// Job queue (ARN-WASM-002.06: serialize in submission order).
let activeJob = null;
const pendingJobs   = [];
const cancelledJobs = new Set();

// ─── Web Crypto SHA-256 ───────────────────────────────────────────────────────

async function sha256hex(text) {
  const data = new TextEncoder().encode(text);
  const buf  = await crypto.subtle.digest('SHA-256', data);
  return Array.from(new Uint8Array(buf))
    .map(b => b.toString(16).padStart(2, '0'))
    .join('');
}

// ─── Build_Fingerprint helper ─────────────────────────────────────────────────

/**
 * Return the hex fingerprint for a compile request.
 * Uses the host-supplied fingerprint when present; otherwise derives one
 * from compile inputs (design section 4).
 */
async function computeBuildFingerprint(req) {
  if (req.build_fingerprint_hex) return req.build_fingerprint_hex;
  const manifest = JSON.stringify({
    source_digest:  req.source_digest?.hex ?? '',
    header_digest:  req.header_digest?.hex ?? '',
    target_triple:  req.target_triple ?? 'wasm32-unknown-unknown',
    flags:          (req.flags ?? []).slice().sort(),
    adapter_digest: req.adapter_digest?.hex ?? '',
  });
  return await sha256hex(manifest);
}

// ─── Job queue helpers ────────────────────────────────────────────────────────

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
    if (reply.status === 'compile_ok' || reply.status === 'compile_ok_cached') {
      lastSuccessfulArtifact = reply;
    }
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

  // Cancellation check (ARN-WASM-002.02).
  if (cancelledJobs.has(req.job_id)) {
    cancelledJobs.delete(req.job_id);
    return {
      protocol_version: PROTOCOL_VERSION,
      job_id:           req.job_id,
      type:             'compile_reply',
      status:           'cancelled',
      project_revision: req.project_revision,
    };
  }

  // Simulated delay (for stale / cancel testing).
  if (simulatedDelayMs > 0) {
    await new Promise(r => setTimeout(r, simulatedDelayMs));
    // Re-check cancellation after delay.
    if (cancelledJobs.has(req.job_id)) {
      cancelledJobs.delete(req.job_id);
      return {
        protocol_version: PROTOCOL_VERSION,
        job_id:           req.job_id,
        type:             'compile_reply',
        status:           'cancelled',
        project_revision: req.project_revision,
      };
    }
  }

  const fp = await computeBuildFingerprint(req);

  // ── Cache lookup (ARN-TEST-001.02) ────────────────────────────────────────
  if (artifactCache.has(fp)) {
    const cached = artifactCache.get(fp);
    return {
      protocol_version:  PROTOCOL_VERSION,
      job_id:            req.job_id,
      type:              'compile_reply',
      status:            'compile_ok_cached',
      build_fingerprint: fp,
      binary_digest:     { algorithm: 'sha256', hex: cached.binary_digest_hex },
      source_digest:     cached.source_digest,
      project_revision:  req.project_revision,
      cache_hit:         true,
    };
  }

  // ── Asset availability (ARN-TOOL-001.09, ARN-TOOL-001.10) ─────────────────
  if (!assetsAvailable) {
    return {
      protocol_version:  PROTOCOL_VERSION,
      job_id:            req.job_id,
      type:              'compile_reply',
      status:            'asset_unavailable',
      reason:            'compiler assets evicted from cache (offline)',
      project_revision:  req.project_revision,
      build_fingerprint: fp,
    };
  }

  // ── Simulation mode ───────────────────────────────────────────────────────
  if (simulationMode) {
    if (injectCompileError) {
      return {
        protocol_version:  PROTOCOL_VERSION,
        job_id:            req.job_id,
        type:              'compile_reply',
        status:            'compile_failed',
        diagnostic:        'simulated: undefined symbol \'foo\'',
        project_revision:  req.project_revision,
        build_fingerprint: fp,
      };
    }
    // Successful simulated compile.
    const binary_digest_hex = await sha256hex('simulated_binary|' + fp);
    const source_digest     = req.source_digest ?? { algorithm: 'sha256', hex: '0'.repeat(64) };
    artifactCache.set(fp, { binary_digest_hex, source_digest });
    return {
      protocol_version:  PROTOCOL_VERSION,
      job_id:            req.job_id,
      type:              'compile_reply',
      status:            'compile_ok',
      build_fingerprint: fp,
      binary_digest:     { algorithm: 'sha256', hex: binary_digest_hex },
      source_digest,
      project_revision:  req.project_revision,
      cache_hit:         false,
    };
  }

  // ── E1 pending — toolchain not yet available (ARN-TOOL-001.02) ────────────
  return {
    protocol_version:              PROTOCOL_VERSION,
    job_id:                        req.job_id,
    type:                          'compile_reply',
    status:                        'toolchain_unavailable',
    target_triple:                 req.target_triple ?? 'wasm32-unknown-unknown',
    flags_used:                    req.flags ?? [],
    build_fingerprint:             fp,
    project_revision:              req.project_revision,
    diagnostic:                    'Browser C toolchain pending E1 feasibility experiment.',
    peak_memory_unavailable_reason:'toolchain not loaded (pending E1)',
  };
}

// ─── Message handler ──────────────────────────────────────────────────────────

self.onmessage = function(e) {
  const msg = e.data;

  // ARN-WASM-002.07: protocol version guard — silently drop malformed messages.
  if (msg?.protocol_version !== PROTOCOL_VERSION) {
    return;
  }

  // ── Control messages ──────────────────────────────────────────────────────

  if (msg.type === 'set_mode') {
    if (typeof msg.simulation_mode  === 'boolean') simulationMode     = msg.simulation_mode;
    if (typeof msg.assets_available === 'boolean') assetsAvailable    = msg.assets_available;
    if (typeof msg.inject_error     === 'boolean') injectCompileError = msg.inject_error;
    if (typeof msg.delay_ms         === 'number')  simulatedDelayMs   = msg.delay_ms;
    self.postMessage({ type: 'mode_set', protocol_version: PROTOCOL_VERSION });
    return;
  }

  if (msg.type === 'clear_cache') {
    artifactCache.clear();
    self.postMessage({ type: 'cache_cleared', protocol_version: PROTOCOL_VERSION });
    return;
  }

  if (msg.type === 'get_last_artifact') {
    self.postMessage({
      type:             'last_artifact',
      protocol_version: PROTOCOL_VERSION,
      artifact:         lastSuccessfulArtifact,
    });
    return;
  }

  // Crash simulation for lifecycle testing (F02).
  if (msg.type === 'simulate_crash') {
    throw new Error('simulated worker crash (T03 test fixture)');
  }

  // ── Job messages ──────────────────────────────────────────────────────────

  if (msg.type === 'cancel') {
    cancelledJobs.add(msg.job_id);
    return;
  }

  if (msg.type === 'compile') {
    // Stale revision check (ARN-WASM-002.07).
    if (msg.project_revision !== undefined) {
      const rev = parseInt(msg.project_revision, 10);
      if (!isNaN(rev)) {
        if (rev < highestRevision) {
          self.postMessage({
            protocol_version:  PROTOCOL_VERSION,
            job_id:            msg.job_id,
            type:              'compile_reply',
            status:            'stale_revision',
            received_revision: msg.project_revision,
            highest_revision:  String(highestRevision),
          });
          return;
        }
        highestRevision = Math.max(highestRevision, rev);
      }
    }
    enqueueJob({ request: msg });
  }
};

// ─── Ready ────────────────────────────────────────────────────────────────────

self.postMessage({
  type:             'worker_ready',
  worker_kind:      'compiler',
  protocol_version: PROTOCOL_VERSION,
});
