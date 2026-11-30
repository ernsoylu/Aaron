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
