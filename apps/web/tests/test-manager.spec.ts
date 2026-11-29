/**
 * T08 Test Manager E2E test — F09, F10, F12, F13 fixtures.
 *
 * Tests the browser-side Test Manager harness lifecycle and oracle verdicts:
 *   1. Correct expected values → Pass verdict (F13).
 *   2. Wrong expected tick 3 → Fail at tick 3, both backends (F09).
 *   3. Empty suite → No-cases status (ARN-TEST-002.02).
 *   4. Missing expectations → Unassessed (ARN-TEST-002).
 *   5. Mid-run calibration event pauses at next unprocessed tick (F10/ARN-SIM-002).
 *   6. Rename preserves binding; remove triggers NeedsRepair (F12/ARN-CGEN-002.10).
 *   7. Runtime calibration change reruns without recompile (F03/ARN-TEST-001.04).
 *   8. Source change marks results stale and recompiles (F03/ARN-TEST-003).
 *
 * Requirements: ARN-TEST-001..005, ARN-TRACE-001, ARN-DICT-001, ARN-SIM-002,
 *               ARN-STATE-001, ARN-FIX-001..003.
 * Fixtures: F03, F09, F10, F12, F13.
 *
 * NOTE: These tests require the full P1 application to be built and running.
 * Run: npm --prefix apps/web run build:app && npm --prefix apps/web run test:e2e -- test-manager
 * The test app page `p1-test-manager-app.html` is part of the T09 UI deliverable.
 */

import { test, expect, type Page } from "@playwright/test";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

interface TestManagerResults {
  // F09 oracle verdicts
  correctExpectationsPass: boolean;
  wrongTick3Fails: boolean;
  wrongTick3FirstMismatchTick: number | null;
  wrongTick3ExpectedValue: number | null;
  wrongTick3ActualValue: number | null;
  emptySuiteNoCases: boolean;
  noExpectationsUnassessed: boolean;
  // F12 binding repair
  renamePreservesBinding: boolean;
  removeTriggersNeedsRepair: boolean;
  // F10 calibration timeline
  calEventAppliedBeforeTick: boolean;
  calEventTick: number | null;
  // F03 cache/rerun rules
  calChangeRerunsWithoutRecompile: boolean;
  sourceChangeMarksStaleThenRecompiles: boolean;
  // F13 instance isolation
  instanceAPass: boolean;
  instanceBPass: boolean;
  instancesIndependent: boolean;
  errors: string[];
}

async function loadTestManagerAndWait(page: Page): Promise<TestManagerResults> {
  await page.goto("/p1-test-manager-app.html");
  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)["AaronTestManagerDone"],
    { timeout: 60_000 }
  );
  return page.evaluate(
    () =>
      (
        globalThis as unknown as {
          AaronTestManagerResults: TestManagerResults;
        }
      ).AaronTestManagerResults
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe("T08 — Test Manager Harness Lifecycle", () => {
  test.skip(
    ({ browserName }) => true,
    "T08 E2E tests require the P1 UI (T09) to be built. " +
      "These tests document required behavior for the test-manager page. " +
      "Un-skip after npm run build:app produces p1-test-manager-app.html."
  );

  // -----------------------------------------------------------------------
  // F09 — Oracle verdicts
  // -----------------------------------------------------------------------

  test("F09: correct expected values → Pass verdict (ARN-TEST-001)", async ({
    page,
  }) => {
    const r = await loadTestManagerAndWait(page);
    expect(
      r.correctExpectationsPass,
      `FanLatch 7-tick with correct expectations must pass (errors: ${r.errors.join("; ")})`
    ).toBe(true);
  });

  test(
    "F09: wrong expected at tick 3 → Fail at tick 3, both backends (ARN-TEST-002.07)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(
        r.wrongTick3Fails,
        "wrong expected at tick 3 must yield Fail"
      ).toBe(true);
      expect(r.wrongTick3FirstMismatchTick).toBe(3);
      expect(r.wrongTick3ExpectedValue).toBe(100);
      expect(r.wrongTick3ActualValue).toBe(0);
    }
  );

  test(
    "F09: empty suite → No-cases status (ARN-TEST-002.02)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(r.emptySuiteNoCases, "empty suite must show No-cases").toBe(true);
    }
  );

  test(
    "F09: no expectations → Unassessed (ARN-TEST-002)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(
        r.noExpectationsUnassessed,
        "case with no expectations must be Unassessed"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // F12 — Interface harness binding repair
  // -----------------------------------------------------------------------

  test(
    "F12: rename preserves binding (ARN-CGEN-002.10, ARN-TEST-002.10)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(r.renamePreservesBinding, "rename must preserve Valid binding").toBe(
        true
      );
    }
  );

  test(
    "F12: removed port marks NeedsRepair retaining authored values (ARN-TEST-002.10)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(
        r.removeTriggersNeedsRepair,
        "removed port must trigger NeedsRepair"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // F10 — Calibration timeline (harness aspects)
  // -----------------------------------------------------------------------

  test(
    "F10: paused calibration event applied before next tick (ARN-SIM-002, ARN-DICT-003.13)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(
        r.calEventAppliedBeforeTick,
        "calibration event must affect the tick it is scheduled for"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // F03 — Cache/rerun rules
  // -----------------------------------------------------------------------

  test(
    "F03: runtime calibration change reruns without recompile (ARN-TEST-001.04)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(
        r.calChangeRerunsWithoutRecompile,
        "calibration change must rerun without recompile"
      ).toBe(true);
    }
  );

  test(
    "F03: source change marks stale then recompiles (ARN-TEST-003)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(
        r.sourceChangeMarksStaleThenRecompiles,
        "source change must mark stale and trigger recompile"
      ).toBe(true);
    }
  );

  // -----------------------------------------------------------------------
  // F13 — Instance isolation
  // -----------------------------------------------------------------------

  test(
    "F13: two independent FanLatch instances pass independently (ARN-STATE-001)",
    async ({ page }) => {
      const r = await loadTestManagerAndWait(page);
      expect(r.instanceAPass, "FanLatch instance A must pass").toBe(true);
      expect(r.instanceBPass, "FanLatch instance B must pass").toBe(true);
      expect(r.instancesIndependent, "instances must be independent").toBe(true);
    }
  );
});
