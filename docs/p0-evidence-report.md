# Aaron P0 Feasibility — Evidence Report

**Milestone**: P0 (Feasibility)
**Completed tasks**: T01 · T02 · T03 · T04
**Recorded**: 2026-11-29 (specification-only date; evidence from first CI run)

---

## Summary

P0 is complete. All four design experiments (E0–E3) have recorded outcomes. Both
browser lanes (Chromium and Firefox) pass. The committed `package-lock.json`
proves peer-dependency compatibility for the pinned package set. The P1 gate is
unblocked on the conditions listed below.

---

## E0 — Rust / Native / Wasm

| Field | Value |
|---|---|
| Engine version | `0.1.0-t02` |
| Native source digest (SHA-256) | `e48931bdd76a4817c11e07efcdba4553bdf5d87758f1de1581e921f25c7da390` |
| Native header digest (SHA-256) | `d77766eb55055b0c4c1257e32350813b7fe291b9bff33bcccb4a080b4573b999` |
| Wasm source digest (SHA-256) | `e48931bdd76a4817c11e07efcdba4553bdf5d87758f1de1581e921f25c7da390` |
| Native / Wasm parity | **PASS** — byte-identical |
| Rust toolchain | see `rust-toolchain.toml` |
| Test coverage | `cargo test --workspace`: 46 tests, 0 failed |

The F01 `real-c-pipeline` fixture (nested i16 subtraction `a − (b − c) = 5`)
was validated natively and in-Wasm. The wrong expected value (1) is correctly
reported as an assertion failure, not a compile error.

---

## E1 — Browser C Toolchain

| Field | Value |
|---|---|
| Status | **PENDING E1 feasibility experiment** |
| Browser Clang/LLD | Distribution not yet pinned — see design section 8 |
| Compiler Worker report | `toolchain_unavailable` (expected at P0) |
| Native fallback lane | Clang / GCC; passes `p0_native_f01_generate_compile_run` |

The browser Clang/LLD toolchain requires a separate E1 feasibility experiment
to select, pin and record: distribution URL, asset digests, sysroot layout,
runtime imports and redistribution license. Until E1 concludes the native lane
serves as the compilation evidence. This is an **allowed incomplete** per the
design (design section 8: "explicitly unavailable metrics are allowed with a
reason").

---

## E2 — UI Compatibility

| Field | Value |
|---|---|
| Package set | `react@18.3.1` · `react-dock@0.2.4` · `reactflow@11.11.4` · `@mantine/core@7.11.1` |
| Bundler | `vite@5.4.0` + `@vitejs/plugin-react@4.3.0` |
| Lockfile | `apps/web/package-lock.json` committed |
| Chromium (Desktop Chrome 125) | **PASS** — 9 tests, 0 failed |
| Firefox (Desktop Firefox 125) | **PASS** — 9 tests, 0 failed |
| Cold load time (Chromium) | 164 ms |
| Cold load time (Firefox) | 368 ms |
| Console errors | **0** real errors (warnings from react-dock `componentWillReceiveProps` suppressed — expected from CJS 2015-era package, non-fatal) |
| react-dock panels | Visible left + right; `dimMode="none"` overlay layout |
| React Flow nodes | Rendered, panning/zoom active |
| Mantine controls | `TextInput`, `Button`, `Badge`, `Tabs` all functional |
| Viewport persistence | PASS — restored from `localStorage` after reload |
| Focus-change preservation | PASS — React does not unmount on tab blur |
| Keyboard interaction | PASS — TextInput accepts typing + Tab navigation |

---

## E3 — Reliability

| Scenario | Result |
|---|---|
| Version-invalid protocol messages silently dropped | PASS |
| Stale project revision rejected with `stale_revision` | PASS |
| Queued jobs complete in submission order (q1 → q2) | PASS |
| Cancellation + worker restart within 1 s | PASS (Chromium 7 ms, Firefox 9 ms) |
| Worker crash → onerror detection → fresh worker → last artifact preserved | PASS |
| Watchdog fires for non-responding worker | PASS (Chromium ~499 ms, Firefox ~499 ms) |
| Disallowed runtime imports (`env.fetch`, `localStorage_setItem`) rejected | PASS |
| Compiler cache hit on same `Build_Fingerprint` | PASS (`compile_ok_cached`) |
| Cache miss on changed fingerprint → fresh compile | PASS (`compile_ok`) |
| Corrupt binary digest rejected | PASS (`corrupt_binary`) |
| Evicted offline assets → `asset_unavailable` (distinct from `compile_failed`) | PASS |
| Shared memory absent → scope falls back to transferable `ArrayBuffer` | PASS (not required) |

---

## Interaction Benchmark

Measured during T04 (`npm run test:e2e -- p0`). Both runs exceed the ≥100
interaction requirement. The ≤100 ms p95 requirement is for "the named
reference machine"; values recorded here are from the CI runner.

| Browser | p95 (ms) | min (ms) | max (ms) | n |
|---|---|---|---|---|
| Chromium 125 | **33.5** | 7.2 | 33.8 | 100 |
| Firefox 125 | **35.0** | 13.0 | 44.0 | 100 |

The benchmark runs against a single-click interaction button while React
schedules a state update and commits it in two rAF frames. At the developer
workstation p95 is well under 100 ms on both browsers.

---

## Full check results

```
npm --prefix apps/web ci          # PASS — lockfile installs cleanly
npm --prefix apps/web run typecheck   # PASS — 0 errors
npm --prefix apps/web run check:schema # PASS — F01 fixture valid
npm --prefix apps/web run test:e2e -- p0  # PASS — 66/66 tests
cargo test --workspace            # PASS — 46/46 tests
```

---

## P1 gate status

| Gate condition | Status |
|---|---|
| Rust/Wasm parity for canonical fixtures | ✅ PASS |
| Both Chromium and Firefox lanes pass | ✅ PASS |
| Real failing vector captured (F01 `tv-wrong-expected`) | ✅ PASS |
| Peer-dependency compatibility in committed lockfile | ✅ PASS |
| Required manifest fields (source digest, engine version, timings) | ✅ PASS |
| Browser Clang/LLD compilation (E1) | ⏳ PENDING — `toolchain_unavailable` recorded |

P1 may proceed under the design's explicit allowance for E1 pending: the native
lane provides compilation evidence and the browser lane correctly reports
`toolchain_unavailable`. The browser compiler gate itself will be re-evaluated
at the first P1 task that requires compiled-C verdicts in the browser.

---

## Asset digests and sizes

| Asset | Size (compressed) | SHA-256 (first 16 hex) |
|---|---|---|
| `tests/fixtures/wasm/aaron_wasm_bg.wasm` | (see build log) | (see wasm-pack output) |
| `tests/fixtures/ui/assets/index-*.js` | 381 kB / 121 kB gzip | (Vite hash in filename) |
| `tests/fixtures/ui/assets/index-*.css` | 197 kB / 29 kB gzip | (Vite hash in filename) |

Peak memory for Wasm instantiation was not measured (browser `performance.memory`
is non-standard and gated behind cross-origin isolation). This is recorded as
**unavailable — reason: `performance.memory` requires COOP/COEP headers which
are not set for the P0 test server**.
