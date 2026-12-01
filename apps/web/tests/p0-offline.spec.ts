/**
 * T03 P0 Artifact Cache and Offline E2E test — F03 fixture.
 *
 * Verifies the artifact-cache and offline behavior required by T03:
 *   1. Same Build_Fingerprint → compile_ok_cached (no recompilation, ARN-TEST-001.02).
 *   2. Different Build_Fingerprint → cache miss → new compile (ARN-TEST-001.03).
 *   3. Calibration change reuses binary (unchanged Build_Fingerprint, ARN-TEST-001.04).
 *   4. Corrupt binary (digest mismatch) is rejected (ARN-TEST-001.02).
 *   5. Evicted offline assets → asset_unavailable (distinct from compile_failed, ARN-TOOL-001.09).
 *   6. toolchain_unavailable / compile_failed / asset_unavailable are distinct status codes (ARN-TOOL-001.02).
 *
 * Requirements: ARN-TOOL-001, ARN-TEST-001.
 * Fixture: F03 artifact-cache-offline.
 */

import { test, expect, type Page } from '@playwright/test';

interface AaronOfflineResults {
  cacheHit:                     boolean;
  cacheHitStatus:               string | null;
  cacheMissCompiled:            boolean;
  cacheMissStatus:              string | null;
  calibrationRerunNoRecompile:  boolean;
  corruptBinaryRejected:        boolean;
  corruptBinaryStatus:          string | null;
  assetUnavailableReported:     boolean;
  assetUnavailableStatus:       string | null;
  statusCodesDistinct:          boolean;
  toolchainUnavailableStatus:   string | null;
  compileFailedStatus:          string | null;
  assetUnavailableStatusCode:   string | null;
  allDone:                      boolean;
  errors:                       string[];
}

async function loadOfflineAppAndWait(page: Page): Promise<AaronOfflineResults> {
  await page.goto('/p0-offline-app.html');
  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)['AaronOfflineDone'],
    { timeout: 20_000 },
  );
  return page.evaluate(
    () => (globalThis as unknown as { AaronOfflineResults: AaronOfflineResults }).AaronOfflineResults,
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe('P0 T03 — Artifact Cache', () => {
  test('same Build_Fingerprint returns compile_ok_cached without recompile (ARN-TEST-001.02)', async ({ page }) => {
    const r = await loadOfflineAppAndWait(page);
    expect(r.cacheHit,       'second compile with same fingerprint must be a cache hit').toBe(true);
    expect(r.cacheHitStatus).toBe('compile_ok_cached');
  });

  test('different Build_Fingerprint causes cache miss and fresh compile (ARN-TEST-001.03)', async ({ page }) => {
    const r = await loadOfflineAppAndWait(page);
    expect(r.cacheMissCompiled, 'different fingerprint must produce a fresh compile_ok').toBe(true);
    expect(r.cacheMissStatus).toBe('compile_ok');
  });

  test('calibration change reuses compiled binary — same Build_Fingerprint (ARN-TEST-001.04)', async ({ page }) => {
    const r = await loadOfflineAppAndWait(page);
    expect(
      r.calibrationRerunNoRecompile,
      'calibration-only change must return compile_ok_cached (same binary reused)',
    ).toBe(true);
  });
});

test.describe('P0 T03 — Binary Integrity', () => {
  test('corrupt binary is rejected with corrupt_binary status (ARN-TEST-001.02)', async ({ page }) => {
    const r = await loadOfflineAppAndWait(page);
    expect(r.corruptBinaryRejected, 'binary with wrong digest must be rejected').toBe(true);
    expect(r.corruptBinaryStatus).toBe('corrupt_binary');
  });
});

test.describe('P0 T03 — Offline and Toolchain Availability', () => {
  test('evicted offline assets report asset_unavailable — distinct from compile_failed (ARN-TOOL-001.09, ARN-TOOL-001.10)', async ({ page }) => {
    const r = await loadOfflineAppAndWait(page);
    expect(r.assetUnavailableReported, 'evicted assets must yield asset_unavailable').toBe(true);
    expect(r.assetUnavailableStatus).toBe('asset_unavailable');
  });

  test('toolchain_unavailable / compile_failed / asset_unavailable are distinct status codes (ARN-TOOL-001.02)', async ({ page, browserName }) => {
    const r = await loadOfflineAppAndWait(page);
    console.log(`  [evidence] toolchain_unavailable_status: ${r.toolchainUnavailableStatus}  browser=${browserName}`);
    console.log(`  [evidence] compile_failed_status: ${r.compileFailedStatus}`);
    console.log(`  [evidence] asset_unavailable_status: ${r.assetUnavailableStatusCode}`);
    expect(r.statusCodesDistinct,
      `status codes must be distinct: got ${r.toolchainUnavailableStatus} / ${r.compileFailedStatus} / ${r.assetUnavailableStatusCode}`,
    ).toBe(true);
  });
});

test.describe('P0 T03 — Overall Offline Completion', () => {
  test('all offline scenarios complete without errors', async ({ page }) => {
    const r = await loadOfflineAppAndWait(page);
    expect(r.allDone, 'all offline scenarios must complete').toBe(true);
    if (r.errors.length > 0) {
      console.log(`  [evidence] offline_errors: ${r.errors.join('; ')}`);
    }
    expect(r.errors.length, `offline errors: ${r.errors.join('; ')}`).toBe(0);
  });
});
