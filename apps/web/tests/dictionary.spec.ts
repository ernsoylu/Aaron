/**
 * T06 Dictionary E2E test — F10 `calibration` fixture (browser-side aspects).
 *
 * Verifies dictionary calibration behavior in the browser:
 *   1. Physical value display: 870 raw, scale=0.1, bias=0.0 → 87.0 °C.
 *   2. Atomic batch commit 800/750 (in either order) succeeds.
 *   3. Atomic batch 800/850 rejected — no entries written.
 *   4. One undo restores 900/850.
 *   5. No-op overlay retains data identity (same values after re-applying same batch).
 *   6. Full DictionaryEntry JSON round-trip preserves all P1 fields.
 *   7. Physical → raw conversion: 87.0 °C, scale=0.1, bias=0.0 → 870.
 *   8. Ties-to-even rounding: 2.5 → 2, 3.5 → 4.
 *
 * Requirements: ARN-DICT-001, ARN-DICT-002, ARN-DICT-003, ARN-DICT-004,
 *               ARN-DICT-003.04, ARN-DICT-003.08, ARN-DICT-003.09.
 * Fixture: F10 calibration.
 */

import { test, expect, type Page } from "@playwright/test";

// ---------------------------------------------------------------------------
// Result type (mirrors window.AaronDictionaryResults)
// ---------------------------------------------------------------------------

interface DictionaryResults {
  physicalDisplay_870: number | null;
  physicalDisplay_870_ok: boolean;
  batch_800_750_ok: boolean;
  batch_800_750_cutIn: number | null;
  batch_800_750_cutOut: number | null;
  batch_800_850_rejected: boolean;
  batch_800_850_no_writes: boolean;
  undo_restores_900_850: boolean;
  noop_data_same: boolean;
  dictEntryRoundTrip: boolean;
  physToRaw_870: number | null;
  physToRaw_roundTrip_ok: boolean;
  tiesToEven_2_5: number | null;
  tiesToEven_3_5: number | null;
  tiesToEven_ok: boolean;
  allDone: boolean;
  errors: string[];
}

async function loadDictionaryAppAndWait(page: Page): Promise<DictionaryResults> {
  await page.goto("/dictionary-app.html");
  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)["AaronDictionaryDone"],
    { timeout: 20_000 }
  );
  return page.evaluate(
    () =>
      (
        globalThis as unknown as {
          AaronDictionaryResults: DictionaryResults;
        }
      ).AaronDictionaryResults
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe("T06 — Raw/physical display (ARN-DICT-004, ARN-DICT-003)", () => {
  test("870 raw with scale=0.1 displays as 87.0 °C", async ({ page }) => {
    const r = await loadDictionaryAppAndWait(page);
    expect(
      r.physicalDisplay_870_ok,
      `physical value must be 87.0, got ${r.physicalDisplay_870}`
    ).toBe(true);
    console.log(`  [evidence] physical_display_870: ${r.physicalDisplay_870}`);
  });
});

test.describe(
  "T06 — Atomic batch commit (ARN-DICT-002, ARN-DICT-003.09)",
  () => {
    test("batch cut_in=800, cut_out=750 commits atomically in either row order", async ({
      page,
    }) => {
      const r = await loadDictionaryAppAndWait(page);
      expect(
        r.batch_800_750_ok,
        `batch 800/750 must commit (750 < 800); errors: ${r.errors.join("; ")}`
      ).toBe(true);
      expect(r.batch_800_750_cutIn, "cut_in must be 800 after commit").toBe(
        800
      );
      expect(r.batch_800_750_cutOut, "cut_out must be 750 after commit").toBe(
        750
      );
    });
  }
);

test.describe(
  "T06 — Atomic batch reject (ARN-DICT-002, ARN-DICT-003.08)",
  () => {
    test("batch cut_in=800, cut_out=850 is rejected — no entries written", async ({
      page,
    }) => {
      const r = await loadDictionaryAppAndWait(page);
      expect(
        r.batch_800_850_rejected,
        "batch 800/850 must be rejected (850 >= 800 violates cut_out < cut_in)"
      ).toBe(true);
      expect(
        r.batch_800_850_no_writes,
        "rejected batch must leave values and revision unchanged"
      ).toBe(true);
    });
  }
);

test.describe("T06 — Undo restores initial calibration (ARN-DICT-003.07)", () => {
  test("one undo (re-apply 900/850) restores cut_in=900, cut_out=850", async ({
    page,
  }) => {
    const r = await loadDictionaryAppAndWait(page);
    expect(
      r.undo_restores_900_850,
      "re-applying 900/850 must restore initial calibration"
    ).toBe(true);
  });
});

test.describe(
  "T06 — No-op overlay idempotence (ARN-DICT-003.10)",
  () => {
    test("re-applying the same values leaves data unchanged", async ({
      page,
    }) => {
      const r = await loadDictionaryAppAndWait(page);
      expect(
        r.noop_data_same,
        "no-op overlay must not change stored values"
      ).toBe(true);
    });
  }
);

test.describe(
  "T06 — DictionaryEntry full P1 serialisation (ARN-DICT-003)",
  () => {
    test("all P1 DictionaryEntry fields survive JSON round-trip", async ({
      page,
    }) => {
      const r = await loadDictionaryAppAndWait(page);
      expect(
        r.dictEntryRoundTrip,
        "DictionaryEntry must serialise/deserialise all P1 fields"
      ).toBe(true);
    });
  }
);

test.describe("T06 — Physical → raw conversion (ARN-DICT-003.12)", () => {
  test("87.0 °C with scale=0.1, bias=0.0 converts to raw 870", async ({
    page,
  }) => {
    const r = await loadDictionaryAppAndWait(page);
    expect(
      r.physToRaw_roundTrip_ok,
      `physicalToRaw(87.0) must return 870, got ${r.physToRaw_870}`
    ).toBe(true);
  });

  test("ties-to-even rounding: 2.5 → 2, 3.5 → 4", async ({ page }) => {
    const r = await loadDictionaryAppAndWait(page);
    expect(
      r.tiesToEven_ok,
      `ties-to-even: 2.5→${r.tiesToEven_2_5} (want 2), 3.5→${r.tiesToEven_3_5} (want 4)`
    ).toBe(true);
  });
});

test.describe("T06 — Overall dictionary completion", () => {
  test("all dictionary scenarios complete without errors", async ({ page }) => {
    const r = await loadDictionaryAppAndWait(page);
    expect(r.allDone, "dictionary test fixture must complete").toBe(true);
    if (r.errors.length > 0) {
      console.log(`  [evidence] dictionary_errors: ${r.errors.join("; ")}`);
    }
    expect(
      r.errors.length,
      `dictionary must complete without errors; got: ${r.errors.join("; ")}`
    ).toBe(0);
  });
});
