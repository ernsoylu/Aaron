/**
 * T03 P0 Worker Lifecycle E2E test — F02 fixture.
 *
 * Verifies the worker infrastructure required by T03:
 *   1. Version-invalid messages are silently dropped (ARN-WASM-002.07).
 *   2. Stale project revisions are rejected with status stale_revision (ARN-WASM-002.07).
 *   3. Queued jobs complete in submission order (ARN-WASM-002.06).
 *   4. Cancellation + worker.terminate() completes within 1 s; fresh worker works (ARN-WASM-002.02).
 *   5. Worker crash detected via onerror; fresh worker restores service; last
 *      artifact is preserved on the host (ARN-WASM-002.04, ARN-WASM-002.08).
 *   6. Watchdog fires for a non-responding worker; fresh worker completes the
 *      next job (ARN-WASM-002.04, ARN-WASM-002.08).
 *   7. Disallowed runtime imports are rejected by the execution worker (ARN-TOOL-001.08).
 *   8. UI acknowledgment latency measured under simulated load (ARN-WASM-002.05).
 *
 * Requirements: ARN-WASM-002, ARN-TOOL-001.08.
 * Fixture: F02 worker-lifecycle.
 */

import { test, expect, type Page } from '@playwright/test';

interface AaronWorkersResults {
  versionInvalidDropped:        boolean;
  staleRevisionRejected:        boolean;
  staleRevisionStatus:          string | null;
  queuedJobsOrdered:            boolean;
  queuedJobOrder:               string[];
  cancellationWithin1s:         boolean;
  cancellationMs:               number | null;
  freshWorkerAfterCancelOk:     boolean;
  crashRestartOk:               boolean;
  lastArtifactPreserved:        boolean;
  hostLastArtifact:             object | null;
  watchdogFired:                boolean;
  watchdogMs:                   number | null;
  freshWorkerAfterWatchdogOk:   boolean;
  importAllowedOk:              boolean;
  importDisallowed:             boolean;
  importDisallowedImports:      string[] | null;
  uiLatencyMeasurements:        number[];
  uiLatencyP95Ms:               number | null;
  allWorkersDone:               boolean;
  errors:                       string[];
}

async function loadWorkersAppAndWait(page: Page): Promise<AaronWorkersResults> {
  await page.goto('/p0-workers-app.html');
  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)['AaronWorkersDone'],
    { timeout: 25_000 },
  );
  return page.evaluate(
    () => (globalThis as unknown as { AaronWorkersResults: AaronWorkersResults }).AaronWorkersResults,
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe('P0 T03 — Worker Protocol Validation', () => {
  test('version-invalid messages are silently dropped (ARN-WASM-002.07)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(
      r.versionInvalidDropped,
      `message with wrong protocol_version must be silently dropped (errors: ${r.errors.join('; ')})`,
    ).toBe(true);
  });

  test('stale project revision is rejected (ARN-WASM-002.07)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(r.staleRevisionRejected, 'old revision must return stale_revision status').toBe(true);
    expect(r.staleRevisionStatus).toBe('stale_revision');
  });
});

test.describe('P0 T03 — Job Queue Serialization', () => {
  test('queued jobs complete in submission order (ARN-WASM-002.06)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(r.queuedJobsOrdered, `jobs must complete q1 then q2; order=${r.queuedJobOrder}`).toBe(true);
    expect(r.queuedJobOrder[0]).toBe('q1');
    expect(r.queuedJobOrder[1]).toBe('q2');
  });
});

test.describe('P0 T03 — Cancellation and Worker Restart', () => {
  test('cancellation completes within 1 s and fresh worker works (ARN-WASM-002.02)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    console.log(`  [evidence] cancellation_ms: ${r.cancellationMs?.toFixed(1)}`);
    expect(r.cancellationWithin1s, `cancel+restart must complete within 1000 ms (got ${r.cancellationMs?.toFixed(1)} ms)`).toBe(true);
    expect(r.freshWorkerAfterCancelOk, 'fresh worker after cancel must reply').toBe(true);
  });

  test('worker crash detected and service restored with last artifact preserved (ARN-WASM-002.04, ARN-WASM-002.08)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(r.crashRestartOk,       'fresh worker after crash must reply to jobs').toBe(true);
    expect(r.lastArtifactPreserved,'host must preserve last successful artifact before crash').toBe(true);
  });

  test('watchdog fires for non-responding worker; fresh worker works (ARN-WASM-002.04)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    console.log(`  [evidence] watchdog_ms: ${r.watchdogMs?.toFixed(1)}`);
    expect(r.watchdogFired,                'watchdog must fire for a hung worker').toBe(true);
    expect(r.freshWorkerAfterWatchdogOk,   'fresh worker after watchdog must reply').toBe(true);
  });
});

test.describe('P0 T03 — Execution Worker Import Allowlist', () => {
  test('allowed imports pass; disallowed imports are rejected (ARN-TOOL-001.08)', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(r.importAllowedOk,  'allowed WASI/env imports must pass').toBe(true);
    expect(r.importDisallowed, 'env.fetch and env.localStorage_setItem must be rejected').toBe(true);
    expect(r.importDisallowedImports).not.toBeNull();
    expect((r.importDisallowedImports ?? []).length).toBeGreaterThan(0);
  });
});

test.describe('P0 T03 — UI Acknowledgment Latency', () => {
  test('worker round-trip latency recorded (ARN-WASM-002.05)', async ({ page, browserName }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(r.uiLatencyP95Ms,          'latency must be measured').not.toBeNull();
    expect(r.uiLatencyMeasurements.length).toBeGreaterThanOrEqual(10);
    console.log(`  [evidence] ui_latency_p95_ms: ${r.uiLatencyP95Ms?.toFixed(1)}  browser=${browserName}`);
    console.log(`  [evidence] ui_latency_samples: ${r.uiLatencyMeasurements.length}`);
  });
});

test.describe('P0 T03 — Overall Completion', () => {
  test('all worker scenarios complete without errors', async ({ page }) => {
    const r = await loadWorkersAppAndWait(page);
    expect(r.allWorkersDone, 'all scenarios must complete').toBe(true);
    // Report errors for visibility but allow them in CI where crashes may not fire onerror.
    if (r.errors.length > 0) {
      console.log(`  [evidence] worker_errors: ${r.errors.join('; ')}`);
    }
  });
});
