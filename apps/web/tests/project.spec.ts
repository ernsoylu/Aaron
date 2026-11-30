/**
 * Project structure: .proj with models, data dictionaries, tests and
 * requirements; File / Add to Project menus; browser storage; zip export/open.
 */

import { test, expect, type Page } from "@playwright/test";
import { openCodeTab, showPaletteItem } from "./ribbon-helpers";
import * as fs from "fs";
import * as path from "path";

const UI_PATH = "/ui/index.html";

async function loadWorkbench(page: Page): Promise<void> {
  await page.goto(UI_PATH);
  await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 15_000 });
  await page.waitForFunction(() => !!(window as unknown as Record<string, unknown>)["aaronEditor"], { timeout: 10_000 });
}

type Ed = {
  insertBlock(k: string, x: number, y: number): { blockId: string; portMap: Record<string, string> };
  connectPorts(f: string, t: string): { success: boolean };
  getDiagramState(): { blocks: { id: string; name: string }[]; connections: unknown[] };
};
const blockCount = (page: Page) =>
  page.evaluate(() => (window as unknown as { aaronEditor: Ed }).aaronEditor.getDiagramState().blocks.length);

async function menu(page: Page, menuId: string, itemId: string) {
  await page.getByTestId(menuId).click();
  await page.getByTestId(itemId).click();
}

async function createViaPrompt(page: Page, menuId: string, itemId: string, name: string) {
  await menu(page, menuId, itemId);
  await page.getByTestId("name-modal-input").fill(name);
  await page.getByTestId("name-modal-ok").click();
}

test.describe("Project structure", () => {
  test("library blocks live in the top ribbon; the left panel is the project explorer", async ({ page }) => {
    await loadWorkbench(page);
    const ribbon = page.getByTestId("block-ribbon");
    await expect(ribbon).toBeVisible();
    await expect(page.getByTestId("left-panel")).toHaveAttribute("aria-label", "Project explorer");
    await expect(page.getByTestId("project-name")).toHaveText("Untitled.proj");

    const before = await blockCount(page);
    await (await showPaletteItem(page, "add")).click();
    await expect.poll(() => blockCount(page)).toBe(before + 1);
  });

  test("new project, add every file kind, edit a dictionary, survive reload", async ({ page }) => {
    await loadWorkbench(page);
    await createViaPrompt(page, "menu-file", "menu-new-project", "Engine Ctl");
    await expect(page.getByTestId("project-name")).toHaveText("Engine_Ctl.proj");
    await expect(page.getByTestId("explorer-file-models/Model.model")).toBeVisible();

    // Duplicate project names are refused.
    await createViaPrompt(page, "menu-file", "menu-new-project", "Engine_Ctl");
    await expect(page.locator(".mantine-TextInput-error")).toContainText("already stored");
    await page.keyboard.press("Escape");

    await createViaPrompt(page, "menu-add", "menu-new-dictionary", "Signals");
    await createViaPrompt(page, "menu-add", "menu-new-test", "Smoke");
    await createViaPrompt(page, "menu-add", "menu-new-requirement", "SystemReqs");
    for (const p of ["dictionaries/Signals.dd", "tests/Smoke.test", "requirements/SystemReqs.req"])
      await expect(page.getByTestId(`explorer-file-${p}`)).toBeVisible();

    // Each new file opens in its own tab.
    await expect(page.locator('[data-doc-path="requirements/SystemReqs.req"]')).toHaveAttribute("aria-selected", "true");

    // The dictionary opens as a grid; bad cells are flagged and not saved.
    await page.getByTestId("explorer-file-dictionaries/Signals.dd").click();
    await expect(page.getByTestId("dictionary-editor")).toBeVisible();
    await page.getByTestId("dd-add").click();
    await page.getByTestId("dd-name-0").fill("rpm");
    await page.getByTestId("dd-type-0").selectOption("u16");
    await page.getByTestId("dd-value-0").fill("70000");
    await expect(page.getByTestId("dd-status")).toContainText("Not saved");
    await expect(page.getByTestId("dd-error-0")).toContainText("u16 range");
    await page.getByTestId("dd-value-0").fill("1500");
    await expect(page.getByTestId("dd-status")).toHaveText("Saved");

    // The JSON view is the escape hatch; bad content is refused there too.
    const panel = page.getByTestId("center-area").locator('[role="tabpanel"]:visible');
    await panel.getByTestId("doc-view-toggle").getByText("JSON").click();
    const editor = panel.getByTestId("file-editor-text");
    await expect(editor).toHaveValue(/"rpm"/);
    await editor.fill('{"entries":[{"id":"d1","name":"rpm","signal_type":"u16"}]');
    await panel.getByTestId("file-editor-apply").click();
    await expect(panel.getByTestId("file-editor-error")).toContainText("invalid JSON");
    await editor.fill('{"entries":[{"id":"d1","name":"rpm","signal_type":"u17"}]}');
    await panel.getByTestId("file-editor-apply").click();
    await expect(panel.getByTestId("file-editor-error")).toContainText("signal_type");
    await editor.fill('{"entries":[{"id":"d1","name":"rpm","signal_type":"u16","initial_value":1500}]}');
    await panel.getByTestId("file-editor-apply").click();
    await expect(panel.getByTestId("file-editor-status")).toHaveText("Saved");
    await panel.getByTestId("doc-view-toggle").getByText("Editor").click();
    await expect(page.getByTestId("dd-name-0")).toHaveValue("rpm");

    // Edit the model, then reload: the project, the block and the dictionary persist.
    await page.getByTestId("explorer-file-models/Model.model").click();
    await page.waitForFunction(() => !!(window as unknown as Record<string, unknown>)["aaronEditor"]);
    await page.evaluate(() => (window as unknown as { aaronEditor: Ed }).aaronEditor.insertBlock("inport", 80, 80));
    await page.waitForTimeout(600); // autosave debounce
    await loadWorkbench(page);
    await expect(page.getByTestId("project-name")).toHaveText("Engine_Ctl.proj");
    await expect.poll(() => blockCount(page)).toBe(1);
    await page.getByTestId("explorer-file-dictionaries/Signals.dd").click();
    await expect(page.getByTestId("dd-name-0")).toHaveValue("rpm");
    await expect(page.getByTestId("dd-value-0")).toHaveValue("1500");
  });

  test("export to .zip and open it again; Generate C builds the entry model", async ({ page }) => {
    await loadWorkbench(page);
    await createViaPrompt(page, "menu-file", "menu-new-project", "RoundTrip");
    await createViaPrompt(page, "menu-add", "menu-new-model", "Second");
    const ok = await page.evaluate(() => {
      const ed = (window as unknown as { aaronEditor: Ed }).aaronEditor;
      const a = ed.insertBlock("inport", 50, 50);
      const out = ed.insertBlock("outport", 300, 50);
      return ed.connectPorts(a.portMap["out"], out.portMap["in"]).success;
    });
    expect(ok).toBe(true);
    await openCodeTab(page);
    await page.getByTestId("entry-model-select").selectOption("models/Second.model");
    await page.getByTestId("function-name-input").fill("Passthrough");

    const download = page.waitForEvent("download");
    await menu(page, "menu-file", "menu-export");
    const zipPath = await (await download).path();
    expect(zipPath).toBeTruthy();

    // Open the export: same name is stored, so confirm → replace.
    page.once("dialog", (d) => void d.accept());
    await page.getByTestId("open-project-files-input").setInputFiles(zipPath!);
    await expect(page.getByTestId("project-status")).toContainText("Opened RoundTrip.proj (2 files)");
    await expect(page.getByTestId("explorer-file-models/Second.model")).toContainText("★");
    await expect.poll(() => blockCount(page)).toBe(2);

    await page.getByTestId("run-generate-btn").click();
    await expect(page.getByTestId("generate-status")).toContainText("Generated Passthrough");
  });

  test("open rejects a project whose listed file is missing, keeping the open one", async ({ page }) => {
    await loadWorkbench(page);
    const proj = JSON.stringify({
      format: "aaron-proj/1",
      name: "Broken",
      compiler: { entry_model: "models/A.model", function_name: "F" },
      files: [{ path: "models/A.model", kind: "model" }],
    });
    await page.getByTestId("open-project-files-input").setInputFiles({
      name: "Broken.proj",
      mimeType: "application/json",
      buffer: Buffer.from(proj),
    });
    await expect(page.getByTestId("project-status")).toContainText("models/A.model is listed in Broken.proj but was not selected");
    await expect(page.getByTestId("project-name")).toHaveText("Untitled.proj");
  });

  test("add an existing model whose port IDs are not editor-style; it loads and generates", async ({ page }) => {
    // FlagAtBit7: ports like "port-val-out", not "<block>:<port>".
    const doc = JSON.parse(fs.readFileSync(path.join(__dirname, "../../../fixtures/p1/flag-at-bit7.aaron"), "utf8"));
    const model = doc.models[0];
    await loadWorkbench(page);
    await page.getByTestId("add-existing-input").setInputFiles({
      name: "FlagAtBit7.model",
      mimeType: "application/json",
      buffer: Buffer.from(JSON.stringify({ model, layout: {} })),
    });
    await expect(page.getByTestId("explorer-file-models/FlagAtBit7.model")).toBeVisible();
    await expect.poll(() => blockCount(page)).toBe(model.blocks.length);
    const conns = await page.evaluate(
      () => (window as unknown as { aaronEditor: Ed }).aaronEditor.getDiagramState().connections
    );
    expect(conns).toEqual(expect.arrayContaining(model.connections.map((c: unknown) => expect.objectContaining(c as Record<string, unknown>))));
    expect(conns.length).toBe(model.connections.length);

    await openCodeTab(page);
    await page.getByTestId("entry-model-select").selectOption("models/FlagAtBit7.model");
    await page.getByTestId("run-generate-btn").click();
    await expect(page.getByTestId("generate-status")).toContainText("Generated MyFunction");
  });
});
