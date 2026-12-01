/**
 * Block library (block_list.md tranche): ribbon categories, default
 * parameters, the property inspector and C generation of a library block.
 */

import { test, expect, type Page } from "@playwright/test";
import { openCodeTab, showPaletteItem } from "./ribbon-helpers";

const UI_PATH = "/ui/index.html";

type Ed = {
  insertBlock(k: string, x: number, y: number): { blockId: string; portMap: Record<string, string> };
  connectPorts(f: string, t: string): { success: boolean };
  selectBlock(id: string): void;
  setBlockType(id: string, group: number, t: string): boolean;
  getDiagramState(): { blocks: { id: string; name: string; parameters: Record<string, unknown> }[] };
  validateDiagramNow(): { severity?: string; message: string }[];
};
const ed = (page: Page) => page.evaluate.bind(page);

async function load(page: Page) {
  await page.goto(UI_PATH);
  await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 15_000 });
  await page.waitForFunction(() => !!(window as unknown as Record<string, unknown>)["aaronEditor"], { timeout: 10_000 });
}

test.describe("Block library", () => {
  test("ribbon lists the library by category", async ({ page }) => {
    await load(page);
    const ribbon = page.getByTestId("block-ribbon");
    for (const k of ["product", "pid", "lookup_1d", "logical", "delay", "terminator"]) {
      await expect(await showPaletteItem(page, k)).toBeVisible();
      await page.keyboard.press("Escape");
    }
    await expect(ribbon.getByText("Discrete", { exact: true })).toBeVisible();
    expect(await page.getByTestId("block-palette").locator("[data-palette-kind]").count()).toBe(44);
  });

  test("inspector edits a Gain; the model validates and generates C", async ({ page }) => {
    await load(page);
    const gainId = await ed(page)(() => {
      const e = (window as unknown as { aaronEditor: Ed }).aaronEditor;
      const a = e.insertBlock("inport", 50, 50);
      const g = e.insertBlock("gain", 250, 50);
      const y = e.insertBlock("outport", 450, 50);
      for (const b of [a, g, y]) e.setBlockType(b.blockId, 0, "f64");
      const s = e.getDiagramState().blocks;
      const port = (id: string, n: string) => `${id}:${n}`;
      e.connectPorts(port(s[0].id, "out"), port(s[1].id, "in"));
      e.connectPorts(port(s[1].id, "out"), port(s[2].id, "in"));
      e.selectBlock(g.blockId);
      return g.blockId;
    });

    const inspector = page.getByTestId("block-inspector");
    await expect(inspector).toBeVisible();
    await expect(page.getByTestId("inspector-param-gain")).toHaveValue("1");
    await page.getByTestId("inspector-param-gain").fill("abc");
    await page.getByTestId("inspector-apply").click();
    await expect(page.getByTestId("inspector-error")).toContainText("finite number");

    await page.getByTestId("inspector-name").fill("k_scale");
    await page.getByTestId("inspector-param-gain").fill("2.5");
    await page.getByTestId("inspector-apply").click();
    await expect.poll(() =>
      ed(page)((id) => (window as unknown as { aaronEditor: Ed }).aaronEditor.getDiagramState().blocks.find((b) => b.id === id), gainId)
    ).toMatchObject({ name: "k_scale", parameters: { gain: 2.5 } });
    expect(await ed(page)(() => (window as unknown as { aaronEditor: Ed }).aaronEditor.validateDiagramNow())).toEqual([]);

    await openCodeTab(page);
    await page.getByTestId("run-generate-btn").click();
    await expect(page.getByTestId("generate-status")).toContainText("Generated MyFunction");
    await page.getByTestId("open-c-preview-btn").click();
    await expect(page.getByText(/2\.5e0 \* |\* 2\.5e0/).first()).toBeVisible();
  });
});
