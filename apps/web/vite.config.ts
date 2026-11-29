/**
 * Vite build configuration for the Aaron Workbench P0 UI prototype.
 *
 * Output directory: tests/fixtures/ui/
 * This directory is served by the existing tests/fixtures/serve.mjs, so the
 * Playwright test at http://127.0.0.1:3002/ui/index.html finds the built app
 * without a separate dev server.
 *
 * base: './' generates relative asset references so the HTML is portable
 * regardless of the URL prefix under which it is served.
 *
 * Requirements: ARN-UI-001, ARN-UI-001.05 (peer-compatible lockfile).
 */
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],

  // Use relative asset paths so the built HTML works from /ui/index.html.
  base: './',

  build: {
    outDir: 'tests/fixtures/ui',
    // Always clear the output directory before a fresh build so stale assets
    // from previous builds (with different content hashes) are removed.
    emptyOutDir: true,
  },
});
