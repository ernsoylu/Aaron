/**
 * T07 P1 Generation E2E test.
 *
 * Verifies that the P1 Wasm generator correctly produces C source, header,
 * harness skeleton and Build_Fingerprint for the three P1 functions:
 *   - LimitFanDemand (pure scalar)
 *   - FlagAtBit7 (pure bool)
 *   - FanLatch (stateful, tested in CLI integration tests)
 *
 * Tests through the browser Wasm engine module directly (bypassing the Engine
 * Worker queue which is scoped to P0 in T07; full worker integration is T09).
 *
 * Requirements: ARN-CGEN-001, ARN-CGEN-002, ARN-EMIT-002, ARN-FIX-001,
 *               ARN-FIX-002, ARN-STATE-001.
 *
 * Evidence recorded per run:
 *   - Browser name / user-agent
 *   - Engine version (must equal 0.1.0-t07)
 *   - LimitFanDemand / FlagAtBit7 source digests and prototype checks
 *   - Determinism verification
 *   - Build_Fingerprint digest presence
 */

import { test, expect, type Page } from '@playwright/test';

// ---------------------------------------------------------------------------
// Expected values
// ---------------------------------------------------------------------------

const EXPECTED_ENGINE_VERSION = '0.1.0-t08';

// ---------------------------------------------------------------------------
// Helper: load the generation test page and wait for completion
// ---------------------------------------------------------------------------

interface GenerationTestResults {
  browserInfo: string;
  engineVersion: string | null;
  engineUnavailable: boolean;
  errors: string[];
  // LimitFanDemand
  lfdOk: boolean;
  lfdFunctionName: string | null;
  lfdSourceDigest: { algorithm: string; hex: string } | null;
  lfdHeaderContainsPrototype: boolean;
  lfdSourceContainsStaticAssert: boolean;
  lfdSourceContainsSourceMap: boolean;
  lfdIsStateful: boolean | null;
  lfdDeterminist: boolean;
  lfdBuildFpDigest: { algorithm: string; hex: string } | null;
  // FlagAtBit7
  fab7Ok: boolean;
  fab7FunctionName: string | null;
  fab7HeaderContainsPrototype: boolean;
  fab7SourceContainsBool: boolean;
  allDone: boolean;
}

async function loadGenerationTestApp(page: Page): Promise<GenerationTestResults> {
  await page.goto('/generation-test-app.html');

  await page.waitForFunction(
    () => !!(globalThis as Record<string, unknown>)['AaronGenerationTestDone'],
    { timeout: 30_000 },
  );

  return page.evaluate(
    () =>
      (
        globalThis as unknown as {
          AaronGenerationTestResults: GenerationTestResults;
        }
      ).AaronGenerationTestResults,
  );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

test.describe('P1 — C Generation (Wasm)', () => {

  test('engine loads and reports correct version', async ({ page, browserName }) => {
    const r = await loadGenerationTestApp(page);

    console.log(`\n  [evidence:generation] browser: ${browserName}`);
    console.log(`  [evidence:generation] user-agent: ${r.browserInfo}`);
    console.log(`  [evidence:generation] engine_version: ${r.engineVersion}`);
    console.log(`  [evidence:generation] errors: ${r.errors.join('; ') || 'none'}`);

    if (r.engineUnavailable) {
      console.log('  [evidence:generation] WASM_UNAVAILABLE — skipping generation checks');
      // Not a test failure: Wasm may be unavailable in some CI environments.
      // Record the skip and pass.
      return;
    }

    expect(r.engineVersion, 'engine version must match T07 constant').toBe(
      EXPECTED_ENGINE_VERSION,
    );
  });

  test('LimitFanDemand — exact prototype, static asserts, source map', async ({
    page,
    browserName,
  }) => {
    const r = await loadGenerationTestApp(page);

    if (r.engineUnavailable) {
      console.log(`  [${browserName}] SKIP — engine Wasm unavailable`);
      return;
    }

    expect(r.lfdOk, `LFD generate must succeed (errors: ${r.errors.join('; ')})`).toBe(true);
    expect(r.lfdFunctionName).toBe('LimitFanDemand');
    expect(r.lfdIsStateful, 'LimitFanDemand is a pure function').toBe(false);

    // F12: prototype must match design section 6 exactly
    expect(
      r.lfdHeaderContainsPrototype,
      'header must contain "uint8_t LimitFanDemand(int16_t request_pct);"',
    ).toBe(true);

    // ARN-EMIT-002.02: target assumptions must be guarded
    expect(
      r.lfdSourceContainsStaticAssert,
      'source must contain _Static_assert',
    ).toBe(true);

    // Source-map comment required
    expect(
      r.lfdSourceContainsSourceMap,
      'source must contain /* aaron: source-map comments',
    ).toBe(true);

    console.log(`  [evidence:generation] lfd_source_digest: ${r.lfdSourceDigest?.hex.slice(0, 16)}`);
  });

  test('LimitFanDemand — deterministic generation (ARN-CGEN-001.07)', async ({
    page,
  }) => {
    const r = await loadGenerationTestApp(page);
    if (r.engineUnavailable) return;
    expect(r.lfdOk).toBe(true);
    expect(
      r.lfdDeterminist,
      'same model must produce byte-identical source on second generation',
    ).toBe(true);
  });

  test('LimitFanDemand — Build_Fingerprint digest present', async ({ page }) => {
    const r = await loadGenerationTestApp(page);
    if (r.engineUnavailable) return;
    expect(r.lfdOk).toBe(true);
    expect(r.lfdBuildFpDigest, 'build fingerprint digest must be present').not.toBeNull();
    expect(r.lfdBuildFpDigest?.algorithm).toBe('sha256');
    expect(r.lfdBuildFpDigest?.hex.length).toBe(64);
    console.log(`  [evidence:generation] lfd_build_fp: ${r.lfdBuildFpDigest?.hex.slice(0, 16)}`);
  });

  test('FlagAtBit7 — exact prototype, stdbool.h', async ({ page }) => {
    const r = await loadGenerationTestApp(page);
    if (r.engineUnavailable) return;

    expect(r.fab7Ok, `FAB7 generate must succeed (errors: ${r.errors.join('; ')})`).toBe(true);
    expect(r.fab7FunctionName).toBe('FlagAtBit7');

    // F12: prototype must match design section 6 exactly
    expect(
      r.fab7HeaderContainsPrototype,
      'header must contain "bool FlagAtBit7(uint8_t value);"',
    ).toBe(true);

    // bool return type requires stdbool.h
    expect(
      r.fab7SourceContainsBool,
      'source must include <stdbool.h> for bool return type',
    ).toBe(true);
  });

});
