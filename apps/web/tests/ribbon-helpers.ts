/** Shared helpers for the tabbed ribbon (library dropdowns, C Code tab). */

import type { Locator, Page } from "@playwright/test";

/** Open the library dropdown holding `kind` and return its (now visible) item. */
export async function showPaletteItem(page: Page, kind: string): Promise<Locator> {
  const item = page.locator(`[data-palette-kind="${kind}"]`);
  if (await item.isVisible()) return item;
  await page.getByTestId("ribbon-tab-modeling").click();
  const cat = await item.getAttribute("data-palette-category");
  await page.getByTestId(`ribbon-cat-${cat}`).click();
  return item;
}

/** Show the C Code ribbon tab (compiler options, Generate, preview). */
export async function openCodeTab(page: Page): Promise<void> {
  await page.getByTestId("ribbon-tab-code").click();
}

/**
 * Open a test screen ready to simulate: the current model becomes y = 2·u
 * (i16) and a new suite "Sim" gets one 20-tick case bound to it.
 */
export async function openSimulation(page: Page): Promise<void> {
  type Ed = {
    insertBlock(k: string, x: number, y: number): { blockId: string; portMap: Record<string, string> };
    connectPorts(f: string, t: string): unknown;
    setBlockParams(id: string, name: string, p: Record<string, unknown>): boolean;
  };
  await page.evaluate(() => {
    const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
    const u = ed.insertBlock("inport", 50, 50);
    const g = ed.insertBlock("gain", 200, 50);
    const y = ed.insertBlock("outport", 350, 50);
    ed.setBlockParams(g.blockId, "Gain", { gain: 2 });
    ed.connectPorts(u.portMap["out"], g.portMap["in"]);
    ed.connectPorts(g.portMap["out"], y.portMap["in"]);
  });
  await page.getByTestId("menu-add").click();
  await page.getByTestId("menu-new-test").click();
  await page.getByTestId("name-modal-input").fill("Sim");
  await page.getByTestId("name-modal-ok").click();
  await page.getByTestId("th-model").selectOption({ index: 1 });
  await page.getByTestId("th-add-case").click();
  await page.getByTestId("sim-step-btn").waitFor();
}
