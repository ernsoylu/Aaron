/**
 * T06 Persistence E2E test — F07 `project-recovery` fixture.
 *
 * Verifies IndexedDB project persistence in both browser targets:
 *   1. Create a new project document with a default 10 ms task.
 *   2. Save to IndexedDB (expectedRevision="0") → revision increments to "1".
 *   3. Load back and verify stable IDs, revision, task period and empty dictionary.
 *   4. Second save with the loaded revision → revision increments to "2".
 *   5. Conflict detection: a save with the wrong expectedRevision throws ConflictError.
 *   6. Newer schema detection: a document with schema "aaron/99.0.0" throws NewerSchemaError.
 *   7. Lossless large tick counter: an integer above JS Number.MAX_SAFE_INTEGER
 *      round-trips as a decimal string.
 *   8. Schema version comparison utilities work correctly.
 *   9. A missing project ID returns null (no crash).
 *
 * Requirements: ARN-PROJ-001, ARN-PROJ-002, ARN-PROJ-001.04, ARN-PROJ-001.09,
 *               ARN-PROJ-001.12.
 * Fixture: F07 project-recovery.
 */

import { test, expect, type Page } from "@playwright/test";

// ---------------------------------------------------------------------------
// Result type (mirrors window.AaronPersistenceResults)
// ---------------------------------------------------------------------------

interface PersistenceResults {
  createOk: boolean;
  saveFirstOk: boolean;
  savedRevision: string | null;
  loadBackOk: boolean;
  loadedProjectId: string | null;
  loadedRevision: string | null;
  loadedTaskPeriod: number | null;
  loadedDictEmpty: boolean;
  saveSecondOk: boolean;
  secondRevision: string | null;
  conflictDetected: boolean;
  conflictErrorType: string | null;
  newerSchemaDetected: boolean;
  newerSchemaErrorType: string | null;
  largeTick: string | null;
  largeTickRoundTrip: boolean;
  schemaVersionCompareOk: boolean;
  missingProjectNull: boolean;
  allDone: boolean;
  errors: string[];
}

async function loadPersistenceAppAndWait(page: Page): Promise<PersistenceResults> {
  await page.goto("/persistence-app.html");
  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)["AaronPersistenceDone"],
    { timeout: 20_000 }
  );
  return page.evaluate(
    () =>
      (
        globalThis as unknown as {
          AaronPersistenceResults: PersistenceResults;
        }
      ).AaronPersistenceResults
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe("T06 — Project creation and persistence (ARN-PROJ-001)", () => {
  test("new project document is created with correct defaults", async ({
    page,
  }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(
      r.createOk,
      `createNewProject must succeed (errors: ${r.errors.join("; ")})`
    ).toBe(true);
  });

  test("new project has the default 10 ms task (ARN-PROJ-001)", async ({
    page,
  }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(r.loadedTaskPeriod, "task period must be 10,000 µs").toBe(10_000);
  });

  test("new project starts with an empty dictionary (ARN-PROJ-001)", async ({
    page,
  }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(r.loadedDictEmpty, "new project dictionaries must be empty").toBe(
      true
    );
  });
});

test.describe("T06 — IndexedDB save and load (ARN-PROJ-002)", () => {
  test("first save succeeds and returns revision 1", async ({ page }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(
      r.saveFirstOk,
      `first save must succeed (errors: ${r.errors.join("; ")})`
    ).toBe(true);
    expect(r.savedRevision, "first save must yield revision '1'").toBe("1");
  });

  test("load-back restores the same project ID and revision", async ({
    page,
  }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(
      r.loadBackOk,
      `load must succeed (errors: ${r.errors.join("; ")})`
    ).toBe(true);
    expect(r.loadedProjectId, "loaded project ID must match").toBe(
      "test-proj-01"
    );
    expect(r.loadedRevision, "loaded revision must be '1'").toBe("1");
  });

  test("second save increments revision to 2", async ({ page }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(
      r.saveSecondOk,
      `second save must succeed (errors: ${r.errors.join("; ")})`
    ).toBe(true);
    expect(r.secondRevision, "second save must yield revision '2'").toBe("2");
  });
});

test.describe(
  "T06 — Conflict detection (ARN-PROJ-001.04)",
  () => {
    test("save with wrong expectedRevision throws ConflictError", async ({
      page,
    }) => {
      const r = await loadPersistenceAppAndWait(page);
      expect(
        r.conflictDetected,
        "ConflictError must be thrown for stale expectedRevision"
      ).toBe(true);
      expect(
        r.conflictErrorType,
        "error name must be ConflictError"
      ).toBe("ConflictError");
    });
  }
);

test.describe(
  "T06 — Newer schema rejection (ARN-PROJ-001.09)",
  () => {
    test("loading a document with a newer schema throws NewerSchemaError", async ({
      page,
    }) => {
      const r = await loadPersistenceAppAndWait(page);
      expect(
        r.newerSchemaDetected,
        "NewerSchemaError must be thrown for schema version 99.0.0"
      ).toBe(true);
      expect(
        r.newerSchemaErrorType,
        "error name must be NewerSchemaError"
      ).toBe("NewerSchemaError");
    });
  }
);

test.describe(
  "T06 — Lossless large tick counter (ARN-PROJ-001.14)",
  () => {
    test("tick counter above JS MAX_SAFE_INTEGER round-trips losslessly", async ({
      page,
    }) => {
      const r = await loadPersistenceAppAndWait(page);
      expect(
        r.largeTick,
        "large tick must be a non-null decimal string"
      ).not.toBeNull();
      expect(
        r.largeTickRoundTrip,
        "tick above 2^53 must survive JSON round-trip as decimal string"
      ).toBe(true);
    });
  }
);

test.describe("T06 — Schema version utilities", () => {
  test("compareSchemaVersions returns correct ordering", async ({ page }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(
      r.schemaVersionCompareOk,
      "schema version comparison must return >0, ==0, <0 correctly"
    ).toBe(true);
  });

  test("loading a missing project ID returns null (not a crash)", async ({
    page,
  }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(
      r.missingProjectNull,
      "loadProject for unknown ID must return null"
    ).toBe(true);
  });
});

test.describe("T06 — Overall persistence completion", () => {
  test("all persistence scenarios complete without fatal errors", async ({
    page,
  }) => {
    const r = await loadPersistenceAppAndWait(page);
    expect(r.allDone, "persistence test fixture must complete").toBe(true);
    if (r.errors.length > 0) {
      console.log(`  [evidence] persistence_errors: ${r.errors.join("; ")}`);
    }
    expect(
      r.errors.length,
      `persistence must complete without errors; got: ${r.errors.join("; ")}`
    ).toBe(0);
  });
});
