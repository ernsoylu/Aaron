/**
 * Ribbon: category dropdowns, drag-drop, contextual Block tab, C Code tab,
 * View tab dock toggles with persisted layout.
 */

import { test, expect, type Page } from "@playwright/test";
import { openCodeTab, showPaletteItem } from "./ribbon-helpers";

type Ed = { getDiagramState(): { blocks: { id: string; kind: string; name: string }[] }; insertBlock(k: string, x: number, y: number): { blockId: string }; selectBlock(id: string): void };

async function loadWorkbench(page: Page): Promise<void> {
  await page.goto("/ui/index.html");
  await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 15_000 });
  await page.waitForFunction(() => !!(window as unknown as Record<string, unknown>)["aaronEditor"], { timeout: 10_000 });
}
const blocks = (page: Page) =>
  page.evaluate(() => (window as unknown as { aaronEditor: Ed }).aaronEditor.getDiagramState().blocks);

test.describe("Ribbon", () => {
  test("category dropdown inserts; drag-drop inserts at the drop point", async ({ page }) => {
    await loadWorkbench(page);
    await page.getByTestId("ribbon-cat-Math").click();
    await expect(page.locator('[data-palette-kind="gain"]')).toBeVisible();
    await page.locator('[data-palette-kind="gain"]').click();
    await expect.poll(async () => (await blocks(page)).filter((b) => b.kind === "gain").length).toBe(1);

    const item = await showPaletteItem(page, "abs");
    // HTML5 drag-and-drop with a shared DataTransfer (dragstart → dragover → drop).
    const dt = await page.evaluateHandle(() => new DataTransfer());
    const pane = page.locator(".react-flow__pane");
    const box = (await pane.boundingBox())!;
    const at = { clientX: box.x + 200, clientY: box.y + 150, dataTransfer: dt };
    await item.dispatchEvent("dragstart", { dataTransfer: dt });
    await pane.dispatchEvent("dragover", at);
    await pane.dispatchEvent("drop", at);
    await expect.poll(async () => (await blocks(page)).filter((b) => b.kind === "abs").length).toBe(1);
  });

  test("a selected block is edited in Properties; C Code tab has generation", async ({ page }) => {
    await loadWorkbench(page);
    const id = await page.evaluate(() => {
      const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
      const b = ed.insertBlock("gain", 100, 100);
      ed.selectBlock(b.blockId);
      return b.blockId;
    });
    const props = page.getByTestId("right-panel");
    await expect(props.getByTestId("block-inspector")).toBeVisible();
    await expect(page.getByTestId("ribbon-tab-block")).toHaveCount(0);
    await props.getByTestId("inspector-name").fill("Kp");
    await props.getByTestId("inspector-apply").click();
    await expect.poll(async () => (await blocks(page)).find((b) => b.id === id)?.name).toBe("Kp");

    await openCodeTab(page);
    await expect(page.getByTestId("run-generate-btn")).toBeVisible();
    await expect(page.getByTestId("function-name-input")).toBeVisible();
  });

  test("Explorer and Properties collapse to side rails; state persists across reload", async ({ page }) => {
    await loadWorkbench(page);
    const status = page.getByTestId("layout-status");
    const center = page.getByTestId("center-area");
    const wide = (await center.boundingBox())!.width;
    for (const k of ["left", "right"]) {
      await expect(status).toHaveAttribute(`data-${k}-visible`, "true");
      await page.getByTestId(`dock-hide-${k}`).click();
      await expect(status).toHaveAttribute(`data-${k}-visible`, "false");
      await expect(page.getByTestId(`dock-reveal-${k}`)).toBeVisible();
    }
    await expect.poll(async () => (await center.boundingBox())!.width).toBeGreaterThan(wide + 200);
    await loadWorkbench(page);
    for (const k of ["left", "right"]) await expect(status).toHaveAttribute(`data-${k}-visible`, "false");
    // The rail expands its panel; the View tab toggles and resets too.
    await page.getByTestId("dock-reveal-left").click();
    await expect(status).toHaveAttribute("data-left-visible", "true");
    await page.getByTestId("ribbon-tab-view").click();
    await page.getByTestId("view-toggle-right").click();
    await expect(status).toHaveAttribute("data-right-visible", "true");
    await page.getByTestId("view-toggle-left").click();
    await page.getByTestId("view-reset-layout").click();
    for (const k of ["left", "right"]) await expect(status).toHaveAttribute(`data-${k}-visible`, "true");
  });

  test("canvas controls: zoom in/out, 100 %, fit, pan/select drag, minimap", async ({ page }) => {
    await loadWorkbench(page);
    await page.getByTestId("ribbon-tab-view").click();
    const level = page.getByTestId("canvas-zoom-level");
    const pct = async () => Number((await level.textContent())!.replace("%", ""));
    await page.getByTestId("canvas-zoom-reset").click();
    await expect(level).toHaveText("100%");
    await page.getByTestId("canvas-zoom-in").click();
    await expect.poll(pct).toBeGreaterThan(100);
    await page.getByTestId("canvas-zoom-reset").click();
    await page.getByTestId("canvas-zoom-out").click();
    await expect.poll(pct).toBeLessThan(100);
    await page.evaluate(() => {
      const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
      ed.insertBlock("gain", 0, 0);
      ed.insertBlock("gain", 2400, 0);
    });
    await page.getByTestId("canvas-fit").click();
    await expect.poll(pct).toBeLessThan(60);
    await page.waitForTimeout(300); // fit animation

    // Select mode: dragging the empty canvas draws a selection box instead of panning.
    await page.getByTestId("canvas-mode").getByText("Select").click();
    const pane = (await page.locator(".react-flow__pane").boundingBox())!;
    await page.mouse.move(pane.x + 5, pane.y + 5);
    await page.mouse.down();
    // Stay clear of the dock's resize handle (right edge) and the minimap (bottom-right).
    await page.mouse.move(pane.x + pane.width - 40, pane.y + pane.height * 0.7, { steps: 8 });
    await page.mouse.up();
    await expect.poll(() =>
      page.evaluate(() => (window as unknown as { aaronEditor: { getDiagramState(): { selectedIds: string[] } } }).aaronEditor.getDiagramState().selectedIds.length)
    ).toBe(2);

    await expect(page.locator(".react-flow__minimap")).toBeVisible();
    await page.getByTestId("canvas-minimap").click();
    await expect(page.locator(".react-flow__minimap")).toHaveCount(0);
  });
});
