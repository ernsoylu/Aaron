/**
 * T08 Scope Transport E2E test — F14 fixture.
 *
 * Tests the browser-side scope chunk transport and backpressure:
 *   1. 10,000 ticks of `(tick mod 32) < 16` with chunk sizes 16 and 19.
 *   2. 624 total transitions (312 rising, 312 falling) (F14).
 *   3. Exact native types, sequence/run IDs, no duplicates/gaps (ARN-SCOPE-002).
 *   4. Chunk-16 and chunk-19 produce identical signals (ARN-SCOPE-002.03).
 *   5. Backpressure pauses sample production when queue fills (ARN-SCOPE-002.09).
 *   6. No shared memory required; baseline ArrayBuffer transport works (ARN-SCOPE-002.05).
 *   7. Wasm memory growth: worker reacquires views before reading further scope data
 *      (ARN-SCOPE-002.06).
 *
 * Requirements: ARN-SCOPE-002.
 * Fixture: F14 scope-chunks.
 *
 * NOTE: These tests require the full P1 application to be built and running.
 * Run: npm --prefix apps/web run build:app && npm --prefix apps/web run test:e2e -- scope
 * The test app page `p1-scope-app.html` is part of the T09 UI deliverable.
 */

import { test, expect, type Page } from "@playwright/test";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

interface ScopeResults {
  // F14 signal correctness
  totalSamples10000: boolean;
  risingTransitions: number | null;
  fallingTransitions: number | null;
  totalTransitions: number | null;
  // Chunk reconstruction
  chunk16ReconstructsCorrectly: boolean;
  chunk19ReconstructsCorrectly: boolean;
  chunk16And19ProduceSameSignal: boolean;
  // No duplicates or gaps
  noDuplicatesNorGaps: boolean;
  // Metadata
  sequenceNumbersCorrect: boolean;
  runRevisionInAllChunks: boolean;
  signalKindBool: boolean;
  // Backpressure
  backpressurePausedProduction: boolean;
  backpressureQueuedBytesReported: boolean;
  // No shared memory required
  workedWithoutSharedMemory: boolean;
  // Memory growth
  wasmMemoryGrowthHandled: boolean;
  errors: string[];
}

async function loadScopeAppAndWait(page: Page): Promise<ScopeResults> {
  await page.goto("/p1-scope-app.html");
  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)["AaronScopeDone"],
    { timeout: 60_000 }
  );
  return page.evaluate(
    () =>
      (
        globalThis as unknown as { AaronScopeResults: ScopeResults }
      ).AaronScopeResults
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe("T08 — Scope Chunk Transport", () => {
  test.skip(
    ({ browserName }) => true,
    "T08 E2E scope tests require the P1 UI (T09) to be built. " +
      "These tests document required behavior for the scope transport. " +
      "Un-skip after npm run build:app produces p1-scope-app.html."
  );

  // -----------------------------------------------------------------------
  // F14 — 10,000 ticks, 624 transitions
  // -----------------------------------------------------------------------

  test(
    "F14: 10,000 samples with correct tick indices (ARN-SCOPE-002)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.totalSamples10000,
        `must have 10,000 samples (errors: ${r.errors.join("; ")})`
      ).toBe(true);
    }
  );

  test(
    "F14: 312 rising and 312 falling transitions (ARN-SCOPE-002.02)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(r.risingTransitions).toBe(312);
      expect(r.fallingTransitions).toBe(312);
      expect(r.totalTransitions).toBe(624);
    }
  );

  // -----------------------------------------------------------------------
  // F14 — Chunk reconstruction
  // -----------------------------------------------------------------------

  test(
    "F14: chunk size 16 reconstructs identical signal (ARN-SCOPE-002.03)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.chunk16ReconstructsCorrectly,
        "chunk-16 must reconstruct correctly"
      ).toBe(true);
    }
  );

  test(
    "F14: chunk size 19 reconstructs identical signal (ARN-SCOPE-002.03)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.chunk19ReconstructsCorrectly,
        "chunk-19 must reconstruct correctly"
      ).toBe(true);
    }
  );

  test(
    "F14: chunk sizes 16 and 19 produce same signal (ARN-SCOPE-002.03)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.chunk16And19ProduceSameSignal,
        "chunk-16 and chunk-19 must produce identical signals"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // F14 — No duplicates or gaps
  // -----------------------------------------------------------------------

  test(
    "F14: no duplicate ticks, no gaps across all chunks (ARN-SCOPE-002)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.noDuplicatesNorGaps,
        "must have no duplicate ticks and no gaps"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // F14 — Chunk metadata
  // -----------------------------------------------------------------------

  test(
    "F14: sequence numbers correct in all chunks (ARN-SCOPE-002)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(r.sequenceNumbersCorrect, "sequence numbers must be monotonic").toBe(
        true
      );
    }
  );

  test(
    "F14: run_revision present in all chunks (ARN-SCOPE-002)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(r.runRevisionInAllChunks, "run_revision must be in all chunks").toBe(
        true
      );
    }
  );

  test(
    "F14: Boolean signal kind in all chunks (ARN-SCOPE-002)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(r.signalKindBool, "signal_kind must be 'bool' for F14 signal").toBe(
        true
      );
    }
  );

  // -----------------------------------------------------------------------
  // Backpressure
  // -----------------------------------------------------------------------

  test(
    "scope backpressure pauses production when queue fills (ARN-SCOPE-002.09)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.backpressurePausedProduction,
        "backpressure must pause sample production"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // No shared memory required (ARN-SCOPE-002.05)
  // -----------------------------------------------------------------------

  test(
    "scope works without SharedArrayBuffer (ARN-SCOPE-002.05)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.workedWithoutSharedMemory,
        "scope must work with baseline ArrayBuffer transport"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // Wasm memory growth (ARN-SCOPE-002.06)
  // -----------------------------------------------------------------------

  test(
    "scope handles Wasm memory growth (ARN-SCOPE-002.06)",
    async ({ page }) => {
      const r = await loadScopeAppAndWait(page);
      expect(
        r.wasmMemoryGrowthHandled,
        "Wasm views must be reacquired after memory growth"
      ).toBe(true);
    }
  );
});
