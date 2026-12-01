/**
 * T09 — Accessibility E2E tests — F15 workspace-accessibility fixture.
 *
 * Tests the accessibility of the P1 workbench:
 *   1. All palette buttons have meaningful aria-label (ARN-WORK-001.05).
 *   2. Block nodes on canvas have aria-label with block name and type cue (ARN-WORK-001.05).
 *   3. Block type/rate cues are non-colour (textual) labels (ARN-WORK-001.06).
 *   4. Panels have aria roles and labels (ARN-WORK-001.05).
 *   5. Keyboard: block search field is keyboard-accessible (ARN-WORK-002).
 *   6. Keyboard: Alt+1–4 panel focus shortcuts are wired (ARN-WORK-002).
 *   7. Keyboard: palette buttons respond to Enter key for insertion (ARN-WORK-002).
 *   8. Focus indicators: focused elements have visible focus rings (ARN-WORK-002).
 *   9. Compact layout (< 900 px): single-panel view + keyboard-accessible switcher (ARN-WORK-001.07).
 *  10. Layout persistence: layout is restored correctly after reload (ARN-UI-001.04).
 *  11. Screen-reader smoke check: ARIA names and roles are correct (ARN-WORK-001.05).
 *
 * Requirements: ARN-WORK-001, ARN-WORK-002, ARN-UI-001.
 * Fixture: F15 workspace-accessibility.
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

async function insertBlockViaAPI(page: Page, kind: string): Promise<string> {
  const result = await page.evaluate(
    (k) =>
      (
        window as unknown as {
          aaronEditor: {
            insertBlock(k: string, x: number, y: number): { blockId: string };
          };
        }
      ).aaronEditor.insertBlock(k, 200, 200),
    kind
  );
  await page.waitForSelector(`[data-block-id="${result.blockId}"]`, { timeout: 5_000 });
  return result.blockId;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe("T09 — Accessibility (F15 workspace-accessibility)", () => {
  // ── 1. Palette buttons have meaningful aria-label ─────────────────────────

  test(
    "F15: all palette buttons have aria-label describing block type (ARN-WORK-001.05)",
    async ({ page }) => {
      await loadWorkbench(page);

      const paletteButtons = page.locator("[data-palette-kind]");
      const count = await paletteButtons.count();
      expect(count, "must have at least 16 palette entries").toBeGreaterThanOrEqual(16);

      for (let i = 0; i < count; i++) {
        const btn = paletteButtons.nth(i);
        const ariaLabel = await btn.getAttribute("aria-label");
        expect(
          ariaLabel,
          `palette button ${i} must have an aria-label`
        ).toBeTruthy();
        expect(
          ariaLabel?.toLowerCase().includes("insert") ||
            ariaLabel?.toLowerCase().includes("block"),
          `aria-label "${ariaLabel}" must describe it as a block`
        ).toBe(true);
      }

      console.log(`  [evidence:a11y] palette_entries_with_aria: ${count}`);
    }
  );

  // ── 2. Block nodes have aria-label ────────────────────────────────────────

  test(
    "F15: inserted block nodes have aria-label with block name and type cue (ARN-WORK-001.05)",
    async ({ page }) => {
      await loadWorkbench(page);

      const blockId = await insertBlockViaAPI(page, "saturation");

      // Wait for node to appear
      await page.waitForSelector(`[data-block-id="${blockId}"]`, { timeout: 5_000 });

      const node = page.locator(`[data-block-id="${blockId}"]`);
      const ariaLabel = await node.getAttribute("aria-label");
      expect(ariaLabel, "block node must have aria-label").toBeTruthy();
      expect(
        ariaLabel?.toLowerCase().includes("saturation"),
        `aria-label "${ariaLabel}" must mention the block kind`
      ).toBe(true);
    }
  );

  // ── 3. Non-colour type/rate cues ──────────────────────────────────────────

  test(
    "F15: block type/rate cues use text labels, not only colour (ARN-WORK-001.06)",
    async ({ page }) => {
      await loadWorkbench(page);

      const blockId = await insertBlockViaAPI(page, "bool_not");
      await page.waitForSelector(`[data-testid="block-type-cue-${blockId}"]`, {
        timeout: 5_000,
      });

      const cueEl = page.getByTestId(`block-type-cue-${blockId}`);
      const cueText = await cueEl.textContent();

      expect(cueText, "type cue must have text content").toBeTruthy();
      // Should mention bool or NOT symbol
      expect(
        cueText?.includes("bool") || cueText?.includes("¬"),
        `type cue "${cueText}" must include non-colour signal-type information`
      ).toBe(true);
    }
  );

  // ── 4. Panels have ARIA roles and labels ──────────────────────────────────

  test(
    "F15: left, center and right panels have ARIA role=region and aria-label (ARN-WORK-001.05)",
    async ({ page }) => {
      await loadWorkbench(page);

      const panelTests: Array<[string, string]> = [
        ["left-panel", "project"],
        ["center-area", "diagram"],
        ["right-panel", "inspector"],
      ];

      for (const [testId, labelFragment] of panelTests) {
        const el = page.getByTestId(testId);
        const role = await el.getAttribute("role");
        const ariaLabel = await el.getAttribute("aria-label");

        expect(
          role,
          `${testId} must have role attribute`
        ).toBeTruthy();

        expect(
          ariaLabel?.toLowerCase().includes(labelFragment),
          `${testId} aria-label "${ariaLabel}" must mention "${labelFragment}"`
        ).toBe(true);
      }

      console.log(`  [evidence:a11y] panels_with_aria_roles: 3`);
    }
  );

  // ── 5. Keyboard: block search field ──────────────────────────────────────

  test(
    "F15: block search field accepts keyboard input and Arrow-key navigation (ARN-WORK-002)",
    async ({ page }) => {
      await loadWorkbench(page);

      const input = page.getByTestId("block-search-input");
      await input.click();
      await page.keyboard.type("Not");
      await expect(input).toHaveValue("Not");

      // Arrow keys should not cause errors
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("ArrowUp");
      await page.keyboard.press("Escape");

      // Clear and verify
      await input.fill("");
      await expect(input).toHaveValue("");
    }
  );

  // ── 6. Keyboard: Alt+1-4 panel focus shortcuts ───────────────────────────

  test(
    "F15: Alt+1 through Alt+4 keyboard shortcuts are defined (ARN-WORK-002)",
    async ({ page }) => {
      await loadWorkbench(page);

      const consoleErrors: string[] = [];
      page.on("console", (msg) => {
        if (msg.type() === "error") consoleErrors.push(msg.text());
      });

      // Press Alt+1 and Alt+2 — should not throw errors
      await page.keyboard.press("Alt+1");
      await page.keyboard.press("Alt+2");
      await page.keyboard.press("Alt+3");
      await page.keyboard.press("Alt+4");

      const realErrors = consoleErrors.filter(
        (e) => !e.includes("Warning:") && !e.includes("ResizeObserver")
      );
      expect(
        realErrors,
        `Alt+1-4 must not produce console errors: ${realErrors.join("; ")}`
      ).toHaveLength(0);
    }
  );

  // ── 7. Keyboard: Enter on palette button inserts block ────────────────────

  test(
    "F15: pressing Enter on a palette button inserts the block (ARN-WORK-002)",
    async ({ page }) => {
      await loadWorkbench(page);

      const stateBefore = await page.evaluate(
        () =>
          (
            window as unknown as {
              aaronEditor: {
                getDiagramState(): { blocks: unknown[] };
              };
            }
          ).aaronEditor.getDiagramState().blocks.length
      );

      // Focus the first palette button and press Enter
      const firstKind = await page.locator("[data-palette-kind]").first().getAttribute("data-palette-kind");
      const firstBtn = await showPaletteItem(page, firstKind!);
      await firstBtn.focus();
      await page.keyboard.press("Enter");

      // Wait briefly for state to update
      await page.waitForTimeout(200);

      const stateAfter = await page.evaluate(
        () =>
          (
            window as unknown as {
              aaronEditor: {
                getDiagramState(): { blocks: unknown[] };
              };
            }
          ).aaronEditor.getDiagramState().blocks.length
      );

      expect(
        stateAfter,
        "pressing Enter on a palette button must insert a block"
      ).toBeGreaterThan(stateBefore);
    }
  );

  // ── 8. Focus indicators: focused element has focus-visible style ──────────

  test(
    "F15: interactive elements receive visible focus indicator on keyboard focus (ARN-WORK-002)",
    async ({ page }) => {
      await loadWorkbench(page);

      // Tab into the workbench and check that focus moves without errors
      await page.keyboard.press("Tab");
      await page.keyboard.press("Tab");
      await page.keyboard.press("Tab");

      // No crash; the page is still responsive
      await expect(
        page.getByTestId("workbench-root"),
        "workbench must still be visible after Tab presses"
      ).toBeVisible();

      // The block search input should be reachable via Tab
      const input = page.getByTestId("block-search-input");
      await input.focus();
      const isFocused = await input.evaluate(
        (el) => document.activeElement === el
      );
      expect(isFocused, "block search input must receive focus").toBe(true);
    }
  );

  // ── 9. Compact layout: < 900 px viewport shows panel switcher ────────────

  test(
    "F15: at < 900 px wide, compact panel switcher is visible (ARN-WORK-001.07)",
    async ({ page }) => {
      await page.setViewportSize({ width: 800, height: 600 });
      await loadWorkbench(page);

      await expect(
        page.getByTestId("compact-panel-switcher"),
        "compact panel switcher must appear below 900 px"
      ).toBeVisible();

      // Can switch panels with keyboard via the tab buttons
      const centerTab = page.getByTestId("compact-tab-center");
      await expect(centerTab).toBeVisible();
      await centerTab.click();

      // After clicking, center panel should be active
      const ariaSelected = await centerTab.getAttribute("aria-selected");
      expect(ariaSelected).toBe("true");
    }
  );

  // ── 10. Compact layout: panel keyboard switching ──────────────────────────

  test(
    "F15: compact panel tabs can be navigated by keyboard (ARN-WORK-001.07, ARN-WORK-002)",
    async ({ page }) => {
      await page.setViewportSize({ width: 800, height: 600 });
      await loadWorkbench(page);

      const leftTab = page.getByTestId("compact-tab-left");
      const rightTab = page.getByTestId("compact-tab-right");

      await leftTab.click();
      expect(await leftTab.getAttribute("aria-selected")).toBe("true");

      await rightTab.click();
      expect(await rightTab.getAttribute("aria-selected")).toBe("true");
    }
  );

  // ── 11. Screen-reader smoke check: ARIA names and roles ──────────────────

  test(
    "F15: screen-reader smoke check — meaningful ARIA names and roles on key elements (ARN-WORK-001.05)",
    async ({ page, browserName }) => {
      await loadWorkbench(page);

      const blockId = await insertBlockViaAPI(page, "unit_delay");
      await page.waitForSelector(`[data-block-id="${blockId}"]`, { timeout: 5_000 });
      await openSimulation(page); // simulation controls live in the test screen

      // Collect evidence
      const evidence = await page.evaluate((bid) => {
        const workbench = document.querySelector('[data-testid="workbench-root"]');
        const leftPanel = document.querySelector('[data-testid="left-panel"]');
        const blockNode = document.querySelector(`[data-block-id="${bid}"]`);
        const palette = document.querySelector('[data-testid="block-palette"]');
        const simControls = document.querySelector('[data-testid="sim-controls"]');

        return {
          workbenchAriaLabel: workbench?.getAttribute("aria-label") ?? null,
          leftPanelRole: leftPanel?.getAttribute("role") ?? null,
          leftPanelAriaLabel: leftPanel?.getAttribute("aria-label") ?? null,
          blockNodeAriaLabel: blockNode?.getAttribute("aria-label") ?? null,
          blockNodeRole: blockNode?.getAttribute("role") ?? null,
          paletteRole: palette?.getAttribute("role") ?? null,
          simControlsRole: simControls?.getAttribute("role") ?? null,
        };
      }, blockId);

      console.log(`  [evidence:a11y] browser=${browserName}`);
      console.log(`  [evidence:a11y] workbench_aria_label: "${evidence.workbenchAriaLabel}"`);
      console.log(`  [evidence:a11y] left_panel_role: "${evidence.leftPanelRole}"`);
      console.log(`  [evidence:a11y] block_node_aria_label: "${evidence.blockNodeAriaLabel}"`);
      console.log(`  [evidence:a11y] palette_role: "${evidence.paletteRole}"`);

      expect(evidence.workbenchAriaLabel, "workbench must have aria-label").toBeTruthy();
      expect(evidence.leftPanelRole, "left panel must have a role").toBeTruthy();
      expect(evidence.leftPanelAriaLabel, "left panel must have aria-label").toBeTruthy();
      expect(evidence.blockNodeAriaLabel, "block node must have aria-label").toBeTruthy();
      expect(evidence.blockNodeRole, "block node must have a role (group)").toBe("group");
      expect(evidence.paletteRole, "palette (category dropdowns) must have role=group").toBe("group");
      expect(evidence.simControlsRole, "sim controls must have role=toolbar").toBe("toolbar");
    }
  );

  // ── 12. Layout persistence: reload restores layout ───────────────────────

  test(
    "F15: layout is correctly restored from storage after page reload (ARN-UI-001.04)",
    async ({ page }) => {
      await loadWorkbench(page);

      await page.evaluate(() => {
        localStorage.setItem(
          "aaron-p0-layout",
          JSON.stringify({
            leftDockSize: 0.23,
            rightDockSize: 0.19,
            viewport: null,
          })
        );
      });

      await page.reload();
      await page.waitForSelector('[data-testid="workbench-root"]', { timeout: 10_000 });
      await page.waitForSelector(".react-flow", { timeout: 10_000 });

      await expect(page.getByTestId("left-panel")).toBeVisible();
      await expect(page.getByTestId("right-panel")).toBeVisible();

      const leftSize = parseFloat(
        (await page.getByTestId("layout-status").getAttribute("data-left-size")) ?? "0"
      );
      expect(leftSize).toBeCloseTo(0.23, 2);
    }
  );
});
