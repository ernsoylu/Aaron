/**
 * Long test cases: the per-tick table renders only the rows in view, so a
 * 10,000-tick case stays editable (it took ~2.8 s per keystroke unwindowed).
 */
import { test, expect, type Page } from "@playwright/test";
type Ed = { insertBlock(k: string, x: number, y: number): { blockId: string; portMap: Record<string, string> }; connectPorts(f: string, t: string): unknown };
const frames = (page: Page) => page.evaluate(() => new Promise<number>((r) => { const t0 = performance.now(); requestAnimationFrame(() => requestAnimationFrame(() => r(performance.now() - t0))); }));
test("a 10,000-tick case renders a window of rows and every tick stays reachable", async ({ page }) => {
  await page.goto("/ui/index.html");
  await page.waitForFunction(() => !!(window as any).aaronEditor);
  await page.getByTestId("menu-file").click(); await page.getByTestId("menu-new-project").click();
  await page.getByTestId("name-modal-input").fill("Perf"); await page.getByTestId("name-modal-ok").click();
  await expect(page.getByTestId("project-name")).toHaveText("Perf.proj");
  await page.evaluate(() => { const ed = (window as any).aaronEditor as Ed; const u = ed.insertBlock("inport", 50, 50), y = ed.insertBlock("outport", 300, 50); ed.connectPorts(u.portMap.out, y.portMap.in); });
  await page.waitForTimeout(600);
  await page.getByTestId("menu-add").click(); await page.getByTestId("menu-new-test").click();
  await page.getByTestId("name-modal-input").fill("T"); await page.getByTestId("name-modal-ok").click();
  await page.getByTestId("th-model").selectOption("models/Model.model");
  await page.getByTestId("th-add-case").click();
  await expect(page.getByTestId("th-table")).toBeVisible();
  const t0 = Date.now();
  await page.getByTestId("th-ticks").fill("10000");
  await expect(page.getByTestId("th-ticks")).toHaveValue("10000");
  await frames(page);
  const render = Date.now() - t0;
  const keys: number[] = [];
  for (let i = 0; i < 5; i++) {
    const s = Date.now(); await page.getByTestId("th-case-desc").press("a"); await frames(page); keys.push(Date.now() - s);
  }
  const rows = await page.locator('[data-testid^="th-row-"]').count();
  await page.getByTestId("th-table").evaluate((t) => { const sc = t.parentElement!; sc.scrollTop = sc.scrollHeight; sc.dispatchEvent(new Event("scroll")); });
  await expect(page.getByTestId("th-row-9999")).toBeVisible();
  await expect(page.getByTestId("th-in-0-9999")).toBeVisible();
  expect(rows, "only the visible window of rows is in the DOM").toBeLessThan(200);
  console.log(`[measure] render10k_ms=${render} keystroke_ms=${keys.join(",")} rows_in_dom=${rows}`);
});
