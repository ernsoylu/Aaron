/**
 * Playwright configuration for Aaron P0/P1 E2E tests.
 *
 * Required browsers (ARN-WASM-001.03): desktop Chromium and Firefox.
 * T02 scope: p0-compiler test verifying the vertical slice.
 * T04 scope: adds the full UI stack tests.
 */

import { defineConfig, devices } from '@playwright/test';

const TEST_PORT = 3002;

export default defineConfig({
  testDir: './tests',

  // Run tests in parallel across files; keep them serial within a file so the
  // evidence record is ordered.
  fullyParallel: false,
  workers: 2,

  // Fail fast on first failure in CI.
  forbidOnly: !!process.env['CI'],
  retries: process.env['CI'] ? 1 : 0,

  // Reporter: human-readable list + JUnit XML for CI.
  reporter: process.env['CI']
    ? [['list'], ['junit', { outputFile: 'test-results/junit.xml' }]]
    : [['list']],

  use: {
    baseURL: `http://127.0.0.1:${TEST_PORT}`,

    // Collect traces on first retry (not every run, to keep CI fast).
    trace: 'on-first-retry',

    // Screen recordings only on failure.
    video: 'retain-on-failure',
  },

  // Spin up the static file server before tests run.
  webServer: {
    command: `node tests/fixtures/serve.mjs ${TEST_PORT}`,
    url: `http://127.0.0.1:${TEST_PORT}/p0-test-app.html`,
    reuseExistingServer: !process.env['CI'],
    stdout: 'pipe',
    stderr: 'pipe',
    timeout: 10_000,
  },

  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] },
    },
    {
      name: 'firefox',
      use: { ...devices['Desktop Firefox'] },
    },
  ],
});
