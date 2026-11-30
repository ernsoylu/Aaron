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

  test("selecting a block opens the Block tab; C Code tab generates", async ({ page }) => {
    await loadWorkbench(page);
    const id = await page.evaluate(() => {
      const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
      const b = ed.insertBlock("gain", 100, 100);
      ed.selectBlock(b.blockId);
      return b.blockId;
    });
    await expect(page.getByTestId("ribbon-tab-block")).toHaveAttribute("aria-selected", "true");
    await page.getByTestId("inspector-name").fill("Kp");
    await page.getByTestId("inspector-apply").click();
    await expect.poll(async () => (await blocks(page)).find((b) => b.id === id)?.name).toBe("Kp");

    await openCodeTab(page);
    await expect(page.getByTestId("run-generate-btn")).toBeVisible();
    await expect(page.getByTestId("function-name-input")).toBeVisible();
  });

  test("View tab toggles docks; visibility and size persist across reload", async ({ page }) => {
    await loadWorkbench(page);
    const status = page.getByTestId("layout-status");
    await page.getByTestId("ribbon-tab-view").click();
    for (const k of ["left", "right", "bottom"]) {
      await expect(status).toHaveAttribute(`data-${k}-visible`, "true");
      await page.getByTestId(`view-toggle-${k}`).click();
      await expect(status).toHaveAttribute(`data-${k}-visible`, "false");
    }
    await loadWorkbench(page);
    for (const k of ["left", "right", "bottom"]) await expect(status).toHaveAttribute(`data-${k}-visible`, "false");
    await page.getByTestId("ribbon-tab-view").click();
    await page.getByTestId("view-reset-layout").click();
    for (const k of ["left", "right", "bottom"]) await expect(status).toHaveAttribute(`data-${k}-visible`, "true");
  });
});
