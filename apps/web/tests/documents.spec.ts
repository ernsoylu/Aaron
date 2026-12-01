/**
 * Document editors: each project file kind opens its own editor in a tab;
 * dictionary ↔ Parameter binding; MIL test harness; requirements and
 * traceability.
 */

import { test, expect, type Page } from "@playwright/test";

const UI_PATH = "/ui/index.html";

type Ed = {
  insertBlock(k: string, x: number, y: number): { blockId: string; portMap: Record<string, string> };
  connectPorts(f: string, t: string): { success: boolean };
  setBlockParams(id: string, name: string, p: Record<string, unknown>): boolean;
  selectBlock(id: string): void;
};

async function loadWorkbench(page: Page): Promise<void> {
  await page.goto(UI_PATH);
  await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 15_000 });
  await page.waitForFunction(() => !!(window as unknown as Record<string, unknown>)["aaronEditor"], { timeout: 10_000 });
}

async function createViaPrompt(page: Page, menuId: string, itemId: string, name: string) {
  await page.getByTestId(menuId).click();
  await page.getByTestId(itemId).click();
  await page.getByTestId("name-modal-input").fill(name);
  await page.getByTestId("name-modal-ok").click();
  if (itemId === "menu-new-project") await expect(page.getByTestId("project-name")).toHaveText(`${name}.proj`);
}

/** Fresh project whose model is y = 2·u (i16); returns the block ids. */
async function gainProject(page: Page, name: string) {
  await loadWorkbench(page);
  await createViaPrompt(page, "menu-file", "menu-new-project", name);
  const ids = await page.evaluate(() => {
    const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
    const u = ed.insertBlock("inport", 50, 50);
    const g = ed.insertBlock("gain", 200, 50);
    const y = ed.insertBlock("outport", 350, 50);
    ed.setBlockParams(g.blockId, "Gain", { gain: 2 });
    ed.connectPorts(u.portMap["out"], g.portMap["in"]);
    ed.connectPorts(g.portMap["out"], y.portMap["in"]);
    return { gain: g.blockId };
  });
  await page.waitForTimeout(600); // autosave debounce
  return ids;
}

const panel = (page: Page) => page.getByTestId("center-area").locator('[role="tabpanel"]:visible');

test.describe("Document editors", () => {
  test("each file kind opens its own editor in its own tab", async ({ page }) => {
    await loadWorkbench(page);
    await createViaPrompt(page, "menu-file", "menu-new-project", "Kinds");
    await createViaPrompt(page, "menu-add", "menu-new-dictionary", "D");
    await createViaPrompt(page, "menu-add", "menu-new-test", "T");
    await createViaPrompt(page, "menu-add", "menu-new-requirement", "R");
    for (const [file, editor] of [
      ["models/Model.model", ".react-flow"],
      ["dictionaries/D.dd", '[data-testid="dictionary-editor"]'],
      ["tests/T.test", '[data-testid="test-harness-editor"]'],
      ["requirements/R.req", '[data-testid="requirements-editor"]'],
    ]) {
      await page.getByTestId(`explorer-file-${file}`).click();
      await expect(page.locator(`[data-doc-path="${file}"]`)).toHaveAttribute("aria-selected", "true");
      await expect(panel(page).locator(editor)).toBeVisible();
    }
    // Four document tabs plus C Preview.
    await expect(page.locator("[data-doc-path]")).toHaveCount(4);
    await page.getByTestId("doc-close-tests/T.test").click();
    await expect(page.locator("[data-doc-path]")).toHaveCount(3);
  });

  test("deleting a dictionary entry or requirement can be undone", async ({ page }) => {
    await loadWorkbench(page);
    await createViaPrompt(page, "menu-file", "menu-new-project", "Undo");
    await createViaPrompt(page, "menu-add", "menu-new-dictionary", "Cal");
    await page.getByTestId("dd-add").click();
    await page.getByTestId("dd-add").click();
    await expect(page.locator('[data-testid^="dd-row-"]')).toHaveCount(2);
    await page.getByTestId("dd-delete-0").click();
    await expect(page.locator('[data-testid^="dd-row-"]')).toHaveCount(1);
    await expect(page.getByTestId("undo-bar")).toContainText("Deleted entry");
    await page.getByTestId("undo-btn").click();
    await expect(page.locator('[data-testid^="dd-row-"]')).toHaveCount(2);
    await expect(page.getByTestId("undo-bar")).toHaveCount(0);
    await expect(page.getByTestId("dd-status")).toHaveText("Saved");

    await createViaPrompt(page, "menu-add", "menu-new-requirement", "R");
    await page.getByTestId("req-add").click();
    await expect(page.locator('[data-testid^="req-row-"]')).toHaveCount(2);
    await panel(page).getByLabel("Delete requirement REQ-002").click();
    await expect(page.locator('[data-testid^="req-row-"]')).toHaveCount(1);
    await page.getByTestId("undo-btn").click();
    await expect(page.locator('[data-testid^="req-row-"]')).toHaveCount(2);
    await expect(page.getByTestId("req-id")).toHaveValue("REQ-002");
  });

  test("dictionary entry binds a Parameter block; Where used reveals it", async ({ page }) => {
    await loadWorkbench(page);
    await createViaPrompt(page, "menu-file", "menu-new-project", "Dict");
    await createViaPrompt(page, "menu-add", "menu-new-dictionary", "Cal");
    await page.getByTestId("dd-add").click();
    await page.getByTestId("dd-name-0").fill("k_gain");
    await page.getByTestId("dd-type-0").selectOption("i16");
    await page.getByTestId("dd-value-0").fill("3");
    await expect(page.getByTestId("dd-status")).toHaveText("Saved");

    await page.getByTestId("explorer-file-models/Model.model").click();
    const id = await page.evaluate(() => {
      const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
      const b = ed.insertBlock("parameter", 100, 100);
      ed.selectBlock(b.blockId);
      return b.blockId;
    });
    await expect(page.getByTestId("right-panel").getByTestId("block-inspector")).toBeVisible();
    await page.getByTestId("inspector-param-param_id").selectOption({ label: "k_gain : i16" });
    await page.getByTestId("inspector-apply").click();
    await expect(page.getByTestId("properties-block")).toContainText("k_gain");
    await page.waitForTimeout(600);

    await page.getByTestId("explorer-file-dictionaries/Cal.dd").click();
    await expect(page.getByTestId("dd-used-0")).toHaveText("1 block");
    await page.getByTestId("dd-used-0").click();
    await page.getByTestId(`dd-reveal-${id}`).click();
    await expect(page.locator('[data-doc-path="models/Model.model"]')).toHaveAttribute("aria-selected", "true");
    await expect(page.getByTestId("block-inspector")).toBeVisible();
  });

  test("test harness: step stimulus, capture baseline, run passes, edited expectation fails", async ({ page }) => {
    await gainProject(page, "Harness");
    await createViaPrompt(page, "menu-add", "menu-new-test", "Step");
    await page.getByTestId("th-model").selectOption("models/Model.model");
    await expect(page.getByTestId("th-interface")).toContainText("Output");
    await page.getByTestId("th-add-case").click();
    await page.getByTestId("th-ticks").fill("6");
    await page.getByTestId("th-gen-0-kind").selectOption("step");
    await page.getByTestId("th-gen-0-time").fill("3");
    await page.getByTestId("th-gen-0-after").fill("5");
    await expect(page.getByTestId("th-in-0-2")).toHaveText("0");
    await expect(page.getByTestId("th-in-0-3")).toHaveText("5");

    await page.getByTestId("th-capture").click();
    await expect(page.getByTestId("th-exp-3")).toHaveValue("10");
    await page.getByTestId("th-run-all").click();
    await expect(page.getByTestId("th-verdict-0")).toHaveText("pass");
    await expect(page.getByTestId("th-act-4")).toHaveText("10");

    await page.getByTestId("th-exp-4").fill("11");
    await page.getByTestId("th-run-all").click();
    await expect(page.getByTestId("th-verdict-0")).toHaveText("fail");
    await expect(page.getByTestId("th-result")).toContainText("first failing tick 4");
    // Results also land in the bottom-dock Test Manager.
    await expect(page.getByTestId("tm-row-case_1")).toContainText("fail");
  });

  test("requirements: link block and test case, statuses, matrix, missing-link highlight", async ({ page }) => {
    const { gain } = await gainProject(page, "Trace");
    // A passing test case.
    await createViaPrompt(page, "menu-add", "menu-new-test", "V");
    await page.getByTestId("th-model").selectOption("models/Model.model");
    await page.getByTestId("th-add-case").click();
    await page.getByTestId("th-capture").click();
    await page.getByTestId("th-run-all").click();
    await expect(page.getByTestId("th-verdict-0")).toHaveText("pass");

    // Select the gain block, then open the requirements.
    await page.getByTestId("explorer-file-models/Model.model").click();
    await page.evaluate((id) => (window as unknown as { aaronEditor: Ed }).aaronEditor.selectBlock(id), gain);
    await createViaPrompt(page, "menu-add", "menu-new-requirement", "Sys");
    await page.getByTestId("req-title").fill("Double the input");
    await expect(page.getByTestId("req-impl-0")).toHaveText("missing");
    await expect(page.getByTestId("req-verif-0")).toHaveText("no tests");
    await page.getByTestId("req-link-block").click();
    await expect(page.getByTestId("req-impl-0")).toHaveText("implemented");
    await page.getByTestId("req-case-select").selectOption({ label: "V › case_1" });
    await page.getByTestId("req-link-case").click();
    await expect(page.getByTestId("req-verif-0")).toHaveText("verified");

    // Matrix shows both links; a new unlinked requirement is highlighted.
    await page.getByTestId("req-add").click();
    await page.getByTestId("req-highlight").check();
    await page.getByTestId("req-view").getByText("Traceability matrix").click();
    await expect(page.getByTestId(`matrix-cell-0-${gain}`)).toHaveAttribute("data-linked", "true");
    await expect(page.getByTestId("matrix-cell-0-case_1")).toHaveAttribute("data-linked", "true");
    await expect(page.getByTestId("matrix-row-1")).toHaveAttribute("data-missing", "true");
    await expect(page.getByTestId("matrix-row-0")).not.toHaveAttribute("data-missing", "true");
    // Clicking a cell toggles the link.
    await page.getByTestId("matrix-cell-1-case_1").click();
    await expect(page.getByTestId("matrix-cell-1-case_1")).toHaveAttribute("data-linked", "true");

    // The block shows an R badge and lists the requirement in Properties.
    await page.waitForTimeout(100);
    await page.getByTestId("explorer-file-models/Model.model").click();
    await expect(page.getByTestId(`req-badge-${gain}`)).toBeVisible();
    await page.evaluate((id) => (window as unknown as { aaronEditor: Ed }).aaronEditor.selectBlock(id), gain);
    await expect(page.getByTestId("properties-reqs")).toContainText("REQ-001");
  });
});
