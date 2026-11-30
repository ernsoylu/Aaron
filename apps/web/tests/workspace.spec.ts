/**
 * T09 — Workspace shell E2E tests.
 *
 * Tests the full P1 workbench layout and functionality:
 *   1. Four-panel layout (left, center, right, bottom) renders (ARN-WORK-001).
 *   2. Tab switching between Diagram and C Preview.
 *   3. Layout (dock sizes) persists across page reload (ARN-UI-001.04).
 *   4. Bottom panel tabs: Scope / Diagnostics / Test Manager.
 *   5. Simulation controls: Step, Run, Pause, Reset (ARN-SIM-001, ARN-SIM-002).
 *   6. Tick counter advances on Step.
 *   7. Scope panel renders without errors (ARN-SCOPE-002.05 — no SharedArrayBuffer).
 *   8. Diagnostics panel shows diagnostics and allows click-to-highlight.
 *   9. C preview panel and Download Bundle button are accessible.
 *  10. Layout reset: pre-set dock sizes are reflected on reload.
 *
 * Requirements: ARN-WORK-001, ARN-WORK-002, ARN-UI-001, ARN-SIM-001, ARN-SIM-002,
 *               ARN-SCOPE-002, ARN-CGEN-002, ARN-DIAG-001.
 */

import { test, expect, type Page } from "@playwright/test";
import { openCodeTab, openSimulation, showPaletteItem } from "./ribbon-helpers";

const UI_PATH = "/ui/index.html";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

async function loadWorkbench(page: Page): Promise<void> {
  await page.goto(UI_PATH);
  await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 15_000 });
  await page.waitForSelector(".react-flow", { timeout: 10_000 });
  await page.waitForFunction(
    () => !!(window as unknown as Record<string, unknown>)["aaronEditor"],
    { timeout: 10_000 }
  );
}

async function insertBlock(page: Page, kind: string, x: number, y: number) {
  const result = await page.evaluate(
    ([k, px, py]) =>
      (window as unknown as { aaronEditor: { insertBlock(k: string, x: number, y: number): { blockId: string } } })
        .aaronEditor.insertBlock(k, px, py),
    [kind, x, y] as [string, number, number]
  );
  // Wait for React to commit the node to the DOM
  await page.waitForSelector(`[data-block-id="${result.blockId}"]`, { timeout: 5_000 });
  return result;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe("T09 — Workspace layout (ARN-WORK-001)", () => {
  // ── 1. Four-panel layout renders ─────────────────────────────────────────

  test("left, center, right and bottom panels are all visible (ARN-WORK-001)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    await expect(
      page.getByTestId("left-panel"),
      "left panel (block library) must be visible"
    ).toBeVisible();

    await expect(
      page.getByTestId("center-area"),
      "center area (diagram editor) must be visible"
    ).toBeVisible();

    await expect(
      page.getByTestId("right-panel"),
      "right panel (inspector) must be visible"
    ).toBeVisible();

    // The modeling screen is clean at the bottom: simulation lives in the test screen.
    await expect(page.getByTestId("bottom-panel")).toHaveCount(0);
    await expect(page.getByTestId("diagnostics-panel"), "diagnostics live in Properties").toBeVisible();
  });

  // ── 2. Tab switching ──────────────────────────────────────────────────────

  test("tabs switch between Diagram and C Preview (ARN-WORK-001)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    // Switch to C Preview
    await page.getByTestId("tab-c-preview").click();
    await expect(page.getByTestId("c-preview-panel")).toBeVisible();

    // Back to Diagram
    await page.getByTestId("tab-diagram").click();
    await expect(page.locator(".react-flow")).toBeVisible();
  });

  // ── 3. Layout persistence across reload ───────────────────────────────────

  test("dock sizes persisted in localStorage are restored on reload (ARN-UI-001.04)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    // Store a known left-dock size
    await page.evaluate(() => {
      localStorage.setItem(
        "aaron-p0-layout",
        JSON.stringify({ leftDockSize: 0.27, rightDockSize: 0.21, viewport: null })
      );
    });

    await page.reload();
    await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 10_000 });

    const leftSize = await page
      .getByTestId("layout-status")
      .getAttribute("data-left-size");

    expect(
      parseFloat(leftSize ?? "0"),
      "left dock size must be restored from localStorage"
    ).toBeCloseTo(0.27, 2);
  });

  // ── 4. Bottom-panel tabs ──────────────────────────────────────────────────

  test("test screen has a simulation panel with Scope and Results tabs (ARN-WORK-001)", async ({
    page,
  }) => {
    await loadWorkbench(page);
    await openSimulation(page);

    await expect(page.getByTestId("sim-panel")).toHaveAttribute("aria-label", /simulation/i);
    await expect(page.getByTestId("sim-tab-scope")).toBeVisible();
    await expect(page.getByTestId("sim-tab-results")).toBeVisible();
  });

  // ── 5. Simulation controls render ─────────────────────────────────────────

  test("simulation controls Step, Run, Pause and Reset are visible (ARN-SIM-001)", async ({
    page,
  }) => {
    await loadWorkbench(page);
    await openSimulation(page);

    await expect(page.getByTestId("sim-step-btn")).toBeVisible();
    await expect(page.getByTestId("sim-run-btn")).toBeVisible();
    await expect(page.getByTestId("sim-pause-btn")).toBeVisible();
    await expect(page.getByTestId("sim-reset-btn")).toBeVisible();
  });

  // ── 6. Tick counter advances on Step ──────────────────────────────────────

  test("tick counter advances when Step is clicked (ARN-SIM-001.02)", async ({
    page,
  }) => {
    await loadWorkbench(page);
    await openSimulation(page);
    const before = await page.getByTestId("sim-tick-label").textContent();
    expect(before).toContain("Tick: 0 /");
    await page.getByTestId("sim-step-btn").click();
    await expect(page.getByTestId("sim-tick-label")).toContainText("Tick: 1 /");
    // The step simulated the model: the scope shows the output at tick 0.
    await expect(page.getByTestId("scope-value-Outport")).toHaveText("0");
  });

  // ── 7. Tick resets to 0 on Reset ─────────────────────────────────────────

  test("Reset returns tick to 0 (ARN-SIM-001.03)", async ({ page }) => {
    await loadWorkbench(page);
    await openSimulation(page);
    await page.getByTestId("sim-step-btn").click();
    await page.getByTestId("sim-step-btn").click();
    await expect(page.getByTestId("sim-tick-label")).toContainText("Tick: 2 /");
    await page.getByTestId("sim-reset-btn").click();
    await expect(page.getByTestId("sim-tick-label")).toContainText("Tick: 0 /");
  });

  // ── 8. Scope panel renders ─────────────────────────────────────────────────

  test("scope panel renders without errors (ARN-SCOPE-002.05)", async ({
    page,
  }) => {
    await loadWorkbench(page);
    await openSimulation(page);

    await page.getByTestId("sim-tab-scope").click();
    await expect(page.getByTestId("scope-panel")).toBeVisible();
    await expect(page.getByTestId("scope-no-probes")).toBeVisible();
    // Run draws every signal to the end of the case.
    await page.getByTestId("sim-run-btn").click();
    await expect(page.getByTestId("sim-tick-label")).toContainText("Tick: 20 / 20");
    await expect(page.getByTestId("scope-lane-Inport")).toBeVisible();
    await expect(page.getByTestId("scope-lane-Outport")).toBeVisible();
  });

  // ── 9. Diagnostics panel renders with clickable entries ───────────────────

  test("diagnostics panel renders and updates with cycle error (ARN-DIAG-001)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    // Create a cycle (two NOTs)
    const notA = await page.evaluate(
      () => (window as unknown as { aaronEditor: { insertBlock(k: string, x: number, y: number, t: string): { blockId: string; portMap: Record<string, string> } } })
        .aaronEditor.insertBlock("bool_not", 100, 100, "bool")
    );
    await page.waitForSelector(`[data-block-id="${notA.blockId}"]`, { timeout: 5_000 });
    const notB = await page.evaluate(
      () => (window as unknown as { aaronEditor: { insertBlock(k: string, x: number, y: number, t: string): { blockId: string; portMap: Record<string, string> } } })
        .aaronEditor.insertBlock("bool_not", 300, 100, "bool")
    );
    await page.waitForSelector(`[data-block-id="${notB.blockId}"]`, { timeout: 5_000 });
    await page.evaluate(
      ([aOut, bIn, bOut, aIn]) => {
        const api = (window as unknown as { aaronEditor: { connectPorts(f: string, t: string): unknown } }).aaronEditor;
        api.connectPorts(aOut, bIn);
        api.connectPorts(bOut, aIn);
      },
      [notA.portMap["out"], notB.portMap["in"], notB.portMap["out"], notA.portMap["in"]] as [string, string, string, string]
    );
    await page.waitForTimeout(200); // let validation diagnostics settle

    // Diagnostics are listed in the Properties panel.
    await expect(page.getByTestId("right-panel").getByTestId("diagnostics-panel")).toBeVisible();

    // Allow DOM to update
    await page.waitForTimeout(200);

    const listEl = page.locator("#diagnostics-list");
    const errorText = await listEl.textContent();
    expect(
      errorText?.includes("ALGEBRAIC_CYCLE") || errorText?.includes("cycle") || errorText?.includes("Algebraic"),
      `diagnostics must show cycle error; got: "${errorText}"`
    ).toBe(true);
  });

  // ── 10. C preview panel and download button ───────────────────────────────

  test("C preview panel shows placeholder and Download Bundle button (ARN-CGEN-002)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    await page.getByTestId("tab-c-preview").click();
    await expect(page.getByTestId("c-preview-panel")).toBeVisible();
    await expect(page.getByTestId("c-preview-text")).toBeVisible();
    await expect(page.getByTestId("download-bundle-btn")).toBeVisible();
  });

  test("Generate C produces source for Inport+Inport → Add → Outport (ARN-CGEN-002)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    const ok = await page.evaluate(() => {
      type Ins = { portMap: Record<string, string> };
      const ed = (window as unknown as {
        aaronEditor: {
          insertBlock(k: string, x: number, y: number): Ins;
          connectPorts(f: string, t: string): { success: boolean };
        };
      }).aaronEditor;
      const a = ed.insertBlock("inport", 50, 50);
      const b = ed.insertBlock("inport", 50, 200);
      const add = ed.insertBlock("add", 300, 120);
      const out = ed.insertBlock("outport", 550, 120);
      const [ia, ib] = Object.keys(add.portMap).filter((k) => k !== "out");
      return [
        ed.connectPorts(a.portMap["out"], add.portMap[ia]),
        ed.connectPorts(b.portMap["out"], add.portMap[ib]),
        ed.connectPorts(add.portMap["out"], out.portMap["in"]),
      ].every((r) => r.success);
    });
    expect(ok, "diagram wiring must succeed").toBe(true);

    await openCodeTab(page);
    await page.getByTestId("run-generate-btn").click();
    await expect(page.getByTestId("generate-status")).toContainText("Generated MyFunction");

    await page.getByTestId("open-c-preview-btn").click();
    const preview = page.getByTestId("c-preview-text");
    await expect(preview).toContainText("MyFunction(");
    await expect(page.getByTestId("download-bundle-btn")).toBeEnabled();
  });

  test("Delete key removes the clicked block and its connections; undo restores", async ({
    page,
  }) => {
    await loadWorkbench(page);
    const id = await page.evaluate(() => {
      type Ins = { blockId: string; portMap: Record<string, string> };
      const ed = (window as unknown as {
        aaronEditor: {
          insertBlock(k: string, x: number, y: number): Ins;
          connectPorts(f: string, t: string): { success: boolean };
        };
      }).aaronEditor;
      const inp = ed.insertBlock("inport", 50, 50);
      const cast = ed.insertBlock("cast", 300, 50);
      ed.connectPorts(inp.portMap["out"], cast.portMap["in"]);
      return cast.blockId;
    });
    type State = { blocks: { id: string }[]; connections: unknown[] };
    const state = () =>
      page.evaluate(
        () =>
          (window as unknown as { aaronEditor: { getDiagramState(): State } }).aaronEditor
            .getDiagramState()
      );
    const before = await state();

    await page.getByTestId(`block-name-${id}`).click();
    await page.keyboard.press("Delete");
    await expect.poll(async () => (await state()).blocks.some((b) => b.id === id)).toBe(false);
    const after = await state();
    expect(after.blocks.length).toBe(before.blocks.length - 1);
    expect(after.connections.length).toBe(before.connections.length - 1);

    await page.keyboard.press("Control+z");
    await expect.poll(async () => (await state()).blocks.some((b) => b.id === id)).toBe(true);
  });

  test("type picker retypes a block and Generate C emits uint16_t", async ({ page }) => {
    await loadWorkbench(page);

    const ids = await page.evaluate(() => {
      type Ins = { blockId: string; portMap: Record<string, string> };
      const ed = (window as unknown as {
        aaronEditor: {
          insertBlock(k: string, x: number, y: number): Ins;
          connectPorts(f: string, t: string): { success: boolean };
          setBlockType(id: string, g: number, t: string): boolean;
        };
      }).aaronEditor;
      const a = ed.insertBlock("inport", 50, 50);
      const b = ed.insertBlock("inport", 50, 200);
      const add = ed.insertBlock("add", 300, 120);
      const out = ed.insertBlock("outport", 550, 120);
      for (const blk of [a, b, out]) ed.setBlockType(blk.blockId, 0, "u16");
      const [ia, ib] = Object.keys(add.portMap).filter((k) => k !== "out");
      // Add is still i16: connections must be refused until it is retyped.
      const refused = !ed.connectPorts(a.portMap["out"], add.portMap[ia]).success;
      return { refused, add, a, b, out, ia, ib };
    });
    expect(ids.refused, "u16 → i16 connection must be refused").toBe(true);

    // Retype Add through the on-node picker (real UI path).
    await page.getByTestId(`block-type-select-${ids.add.blockId}-type`).selectOption("u16");

    const ok = await page.evaluate((x) => {
      const ed = (window as unknown as {
        aaronEditor: { connectPorts(f: string, t: string): { success: boolean } };
      }).aaronEditor;
      return [
        ed.connectPorts(x.a.portMap["out"], x.add.portMap[x.ia]),
        ed.connectPorts(x.b.portMap["out"], x.add.portMap[x.ib]),
        ed.connectPorts(x.add.portMap["out"], x.out.portMap["in"]),
      ].every((r) => r.success);
    }, ids);
    expect(ok, "u16 wiring must succeed").toBe(true);

    await openCodeTab(page);
    await page.getByTestId("run-generate-btn").click();
    await expect(page.getByTestId("generate-status")).toContainText("Generated MyFunction");
    await page.getByTestId("open-c-preview-btn").click();
    await expect(page.getByTestId("c-preview-text")).toContainText("uint16_t MyFunction(");
  });

  // ── 11. Diagram canvas is accessible (ARIA label) ─────────────────────────

  test("diagram canvas has aria-label and is focusable (ARN-WORK-001.05)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    const canvas = page.locator("#diagram-canvas");
    await expect(canvas).toBeVisible();
    const ariaLabel = await canvas.getAttribute("aria-label");
    expect(ariaLabel, "canvas must have aria-label").toBeTruthy();
  });

  // ── 12. Inspector panel renders with interaction buttons ──────────────────

  test("inspector panel renders with Generate C and Interact buttons (ARN-WORK-001)", async ({
    page,
  }) => {
    await loadWorkbench(page);

    await expect(page.getByTestId("right-panel")).toBeVisible();
    await openCodeTab(page);
    await expect(page.getByTestId("run-generate-btn")).toBeVisible();
    await expect(page.getByTestId("interact-btn")).toBeVisible();
  });

  // ── 13. Interaction benchmark for P0 compatibility (ARN-WASM-002.05) ──────

  test(
    "≥100 interactions complete within budget — p95 latency recorded (ARN-WASM-002.05)",
    async ({ page, browserName }) => {
      await loadWorkbench(page);
      await page.waitForTimeout(200);

      const latencies: number[] = await page.evaluate(async () => {
        const run = (
          window as Window & {
            aaronRunBenchmark?: (n: number) => Promise<number[]>;
          }
        ).aaronRunBenchmark;
        if (!run) throw new Error("aaronRunBenchmark not registered");
        return run(100);
      });

      expect(latencies).toHaveLength(100);

      const sorted = [...latencies].sort((a, b) => a - b);
      const p95 = sorted[Math.ceil(sorted.length * 0.95) - 1] ?? 0;
      console.log(
        `  [evidence:workspace] interaction_p95_ms: ${p95.toFixed(2)} browser=${browserName}`
      );
      expect(p95).toBeLessThan(2000);
    }
  );
});
