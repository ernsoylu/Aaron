# Implementation Plan: Aaron Function Workbench

## Overview

Aaron is a browser-based model-based design workbench for developing embedded C functions. This plan covers two milestones: **P0 (Feasibility)** establishes a compilable Rust engine, a browser-hosted C toolchain and a validated UI stack; **P1 (First Usable Workbench)** delivers the first complete learner and engineer workflows for `LimitFanDemand`, `FlagAtBit7` and `FanLatch`.

All tasks are pending. This repository currently has specifications only. See the [requirements](requirements.md) and [design/traceability](design.md). Existing product intent does not count as implementation or test evidence.

The commands below are required interfaces for the future scaffold, not commands verified to exist today. T01–T04 create the named Cargo targets and npm scripts. `npm run test:e2e` must run Chromium and Firefox, not silently select one browser. Tests use fixtures through public APIs and the editor; do not hard-code function names in the engine. No milestone gate test is optional.

## Tasks

## P0 — Feasibility

- [x] **T01 — Establish the minimal contracts and scaffold.**
  - Depends on: nothing.
  - Requirements: ARN-WASM-001, ARN-CGEN-001, ARN-EMIT-002, ARN-TEST-001, ARN-UI-001.
  - Output: proposed Rust/web workspace, versioned schema and generated TypeScript bindings/drift check, fixture IDs, canonical digest contract and minimal C AST/harness interfaces. Define one `i16` nested-subtraction graph plus stable input/output IDs and independent expected value 5 for 10/7/2. Pin Rust and frontend package versions as candidates; record unresolved compiler distribution/runtime choices.
  - Check: `cargo test -p aaron-core schema`; `npm --prefix apps/web run typecheck`; `npm --prefix apps/web run check:schema`.
  - Evidence: F01 serialized round-trip and generated binding consistency. This task defines contracts and creates the scaffold; the first executable compiler experiment is T02.

- [x] **T02 — Compile and execute the actual generated C vertical slice.**
  - Depends on: T01.
  - Requirements: ARN-WASM-001, ARN-WASM-002, ARN-TOOL-001, ARN-TOOL-002, ARN-CGEN-001, ARN-EMIT-002, ARN-TEST-001.
  - Output: minimal Rust validator/generator and C AST printer, generated source/header/typed harness, Wasm engine worker, compiler worker and separately terminable execution worker. Pin compiler/linker/sysroot/runtime assets and redistribution licenses; compile the emitted bytes with explicit target/flags, execute in each browser and native Clang or GCC. Preserve source, harness and binary digests. Include `_Static_assert` and safe P1 arithmetic boundaries.
  - Check: `cargo test -p aaron-core p0_generate`; `cargo test -p aaron-cli --test p0_native`; `npm --prefix apps/web run test:e2e -- p0-compiler`.
  - Evidence: F01 correct output 5 and an intentionally wrong expectation 1 reported as an assertion failure, not a compile failure. Native/Wasm generated source matches. Record three cold/warm repetitions, browser/hardware versions, download size, timings and peak memory or its unavailable reason. A Rust-only execution or precompiled demo does not satisfy this task.

- [x] **T03 — Prove worker failure, cache and offline behavior.**
  - Depends on: T02.
  - Requirements: ARN-WASM-002, ARN-TOOL-001, ARN-TOOL-002, ARN-TEST-001.
  - Output: versioned message validation, serial job queue, revision checks, cancellation/restart, watchdogs, compile/execution memory budgets, content-verified cache, runtime import allowlist and offline asset loading.
  - Check: `npm --prefix apps/web run test:e2e -- p0-workers p0-offline`; `cargo test -p aaron-cli --test runner_limits`.
  - Evidence: F02/F03 late result rejection, cancellation within 1 s, crash/timeout/resource-limit distinctions, forced looping module, corrupt/wrong-target binary rejection, offline reload, missing asset recovery and successful job after worker replacement. Verify no network/storage capability is exposed to the compiled module. Do not claim compiler fallback from scope ArrayBuffer support.

- [x] **T04 — Validate the UI stack and close P0.**
  - Depends on: T02, T03; UI scaffolding can start after T01.
  - Requirements: ARN-UI-001, ARN-WASM-002, ARN-WASM-001, ARN-TOOL-001, ARN-TOOL-002, ARN-CGEN-001, ARN-EMIT-002, ARN-TEST-001.
  - Output: React/Mantine/React Flow/react-dock prototype, committed compatible lockfile, named panel tabs/focus/persistence, reference workload and P0 evidence report. Add test scripts referenced above and CI lanes for both browsers and native compilation.
  - Check: `npm --prefix apps/web ci`; `npm --prefix apps/web run typecheck`; `npm --prefix apps/web run test:e2e -- p0`; `cargo test --workspace`.
  - Evidence: F04 resizing, focus changes, reload and keyboard interaction without lost document state or console errors. Run ≥100 interactions while compiling the reference workload and meet p95 ≤100 ms on the named machine. Record each design E0–E3 outcome. Do not advance to P1 if any browser lane, real failing vector, dependency compatibility or required manifest field is missing; explicitly unavailable memory metrics are allowed with a reason.

## P1 — First usable workbench

- [x] **T05 — Implement the complete P1 semantic engine.**
  - Depends on: P0 gate T04.
  - Requirements: ARN-BLOCK-001, ARN-GRAPH-002, ARN-DIAG-001, ARN-DICT-003, ARN-DICT-004, ARN-SCHED-001, ARN-TIME-001, ARN-SIM-001, ARN-SIM-002, ARN-STATE-001, ARN-FIX-001, ARN-FIX-002, ARN-FIX-003, ARN-EMIT-002.
  - Output: P1 block definitions and help contracts, typed IR, per-port feedthrough validation, stable schedule, reference interpreter, exact scaling and numeric conversions, state/init/commit phases, one-task clock and structured diagnostics. Store the versioned language/timing contract with the core. Reject unsupported constructs on every entry path.
  - Check: `cargo test -p aaron-core p1`; `npm --prefix apps/web run test:e2e -- engine-parity`.
  - Evidence: F05/F08/F10/F11/F13 on native and Wasm; saturating arithmetic, reversed bounds, invalid types/units, tick-zero delay, algebraic cycle versus delayed feedback, stable serialization ordering, manual-base divisibility, off-grid/overflow rejection, reset and two independent instances. Include no-op calibration overlay and valid/invalid atomic batch fixtures.

- [x] **T06 — Add transactional project and dictionary editing.**
  - Depends on: T05.
  - Requirements: ARN-PROJ-001, ARN-PROJ-002, ARN-PROJ-003, ARN-EDIT-003, ARN-DICT-001, ARN-DICT-002, ARN-DICT-003, ARN-DICT-004.
  - Output: versioned archive/unpacked project import/export, canonical JSON, separate layout, IndexedDB transactions, conflict/recovery UI, migration backups, typed dictionary table, raw/physical preview, impact tracking and compound edit history.
  - Check: `cargo test -p aaron-core project`; `npm --prefix apps/web run test:e2e -- persistence dictionary`.
  - Evidence: F07/F10 malformed and oversized archives, traversal, duplicate IDs/entries, unresolved references, newer schema, failed migration, quota failure, second-tab conflict and reopen. Paste 800/750 in either order atomically, reject 800/850 with no writes, undo once to 900/850. Lossless large tick/time serialization and exact physical editing round-trip must pass.

- [x] **T07 — Complete C interfaces, emission and atomic bundles.**
  - Depends on: T05, T06.
  - Requirements: ARN-CGEN-001, ARN-CGEN-002, ARN-EMIT-002, ARN-DIAG-001, ARN-STATE-001, ARN-FIX-001, ARN-FIX-002, ARN-FIX-003.
  - Output: interface editor and exact prototype preview, P1 C lowering, source maps, target assumptions, stable manifests, state/scratch size reporting and transactional downloads. Emit scalar pure functions and caller-owned FanLatch structures. Document native pointer and calibration preconditions.
  - Check: `cargo test -p aaron-core codegen`; `cargo test -p aaron-cli --test generated_c`; `npm --prefix apps/web run test:e2e -- generation`.
  - Evidence: F05/F06/F12/F13; compile exported examples under pinned Clang and GCC with strict C11 warnings and host undefined-behavior sanitizer where supported. Match previews to declarations, reject invalid/reserved/colliding symbols, preserve prior bundle on generation failure, and verify layout-only edits preserve source bytes. Track sanitizer/instrumentation configuration separately.

- [x] **T08 — Implement harness lifecycle, oracle verdicts and trace transport.**
  - Depends on: T06, T07.
  - Requirements: ARN-TEST-001, ARN-TEST-002, ARN-TEST-003, ARN-TEST-004, ARN-TEST-005, ARN-TRACE-001, ARN-DICT-001, ARN-SIM-002, ARN-SCOPE-002, ARN-STATE-001, ARN-FIX-001, ARN-FIX-002, ARN-FIX-003.
  - Output: typed harness descriptor/driver, separate authored suites, CSV/JSON import preview/validation, sparse stimulus hold, fresh per-case state, calibration timelines, binary/result caching, backend/oracle comparison and bounded scope chunks with backpressure.
  - Check: `cargo test -p aaron-core harness`; `npm --prefix apps/web run test:e2e -- test-manager scope`.
  - Evidence: F03/F09/F10/F12/F13/F14. Missing expectations remain Unassessed; empty harness has No-cases; signatures retain expectations with Needs-repair bindings. Runtime calibration changes rerun without recompilation; harness/target/flag changes recompile. A paused update records the next unprocessed tick and replays identically. Both deliberate oracle error and C-source mutation are detected independently.

- [x] **T09 — Complete the accessible learner/engineer workspace.**
  - Depends on: T06, T07, T08.
  - Requirements: ARN-EDIT-001, ARN-EDIT-002, ARN-EDIT-003, ARN-BLOCK-001, ARN-GRAPH-002, ARN-CGEN-002, ARN-SCOPE-002, ARN-WORK-001, ARN-WORK-002.
  - Output: complete palette/canvas, insertion/wiring/fan-out, names/search, copy/paste, stable-ID undo/redo, inspector, dictionary, tabs/docks, C preview/download, simulation controls, scope and clickable diagnostics. Add keyboard-only insertion/connection/panel navigation, ARIA labels, visible focus and redundant type/rate cues, with compact layout below 900 CSS pixels.
  - Check: `npm --prefix apps/web run typecheck`; `npm --prefix apps/web run test:e2e -- editor workspace accessibility`.
  - Evidence: F08/F14/F15. Build all three examples through editor operations. Check browser reload and layout reset; keyboard-only completion, accessible-name/role checks and a recorded screen-reader smoke test. Invalid wiring leaves no dangling edge; paste creates fresh IDs; undo restores prior IDs.

- [x] **T10 — Add CLI replay, reports and standalone exports.**
  - Depends on: T07, T08.
  - Requirements: ARN-HEAD-001, ARN-TEST-005, ARN-CGEN-001, ARN-TRACE-001.
  - Output: `aaron validate`, `simulate`, `generate`, `test --backend native`, `report`; documented options/output paths/time units; JSON/JUnit/human reports; portable CMake/CTest export with no editor dependency.
  - Check: `cargo test -p aaron-cli --test replay`; `cargo run -p aaron-cli -- validate fixtures/p1/fan-latch.aaron`; `cargo run -p aaron-cli -- test --backend native fixtures/p1/fan-latch.aaron`; `cmake -S out/fan-latch -B out/fan-latch/build`; `cmake --build out/fan-latch/build`; `ctest --test-dir out/fan-latch/build --output-on-failure`.
  - Evidence: F12/F16. The replay integration test first generates `out/fan-latch` using the same library as the documented CLI. Compare canonical verdicts/identities, excluding wall-clock/host metadata, and verify exit codes 0/1/2 including no cases and incomplete evidence. Human reports render saved JSON without changing provenance.

- [x] **T11 — Run integrated P1 acceptance and record limitations.**
  - Depends on: T09, T10.
  - Requirements: every P0/P1 group in design section 10, including ARN-DIAG-001 validation scope.
  - Output: CI pipeline, downloadable example projects and bundles, named build/run evidence with commands, results, browser/compiler versions, supported limits and outstanding checks.
  - Check: `cargo test --workspace`; `npm --prefix apps/web run typecheck`; `npm --prefix apps/web run check:schema`; `npm --prefix apps/web run test:e2e -- p1-acceptance`; standalone CMake/CTest on exported fixtures.
  - Evidence: all F01–F16 pass where applicable in a clean Chromium and Firefox session, then after cache/offline reload, project reopen and regeneration. Browser and native backends pass independent expectations and detect the two deliberate mutations. Confirm instance isolation, recovery, cache invalidation and inaccessible/unsupported-tool statuses. Report P0/P1 as incomplete if any required lane has not run.

## Acceptance fixture catalog

Fixture names are planned test identifiers. Expected values below are independently derived; the future tests must compare real model and generated-C outputs to them, not generate expectations from either backend.

| Fixture | Required checks |
| --- | --- |
| F01 `real-c-pipeline` | Generate nested subtraction 10 − (7 − 2) = 5 through public engine APIs. Compile its actual source and harness, run native/browser and prove expected 1 fails. Native/Wasm generation parity. |
| F02 `worker-lifecycle` | Valid/version-invalid messages, stale revision, queued jobs, cancellation ≤1 s, crash/restart, watchdog, execution memory/time limits, UI latency under load. |
| F03 `artifact-cache-offline` | Same compiled inputs reuse binary; changed harness/header/target/flags recompile; runtime calibration/oracle changes rerun; corrupt binary rejected; compiler offline cache complete/missing; unavailable tool distinct from compile error. |
| F04 `ui-feasibility` | Pinned peer-compatible package set, actual react-dock, React Flow viewport preserved across resize/focus/reload and responsive interactions. |
| F05 `primitive-numeric` | i16 32000+2000→32767; −32000−2000→−32768; u8 250+10→255 and 0−1→0; casts −1→u8 0 and 300→u8 255; all Boolean truth combinations; same-tick Compare/Switch; explicit bounds/types. Saturated 32767−(32767−(−1)) = 0, exposing invalid reassociation. |
| F06 `deterministic-publication` | Reorder unordered nodes with IDs preserved; layout edit; deterministic source/fingerprints; changed toolchain/header/config identity; failed generation retains prior bundle marked stale; compile failure never executes old binary. |
| F07 `project-recovery` | Archive round-trip, limits/traversal/duplicate IDs, canceled/failed import, failed migration backup, newer schema rejection, IndexedDB quota error, second-tab conflict, export/reopen and lossless counters beyond JS safe integer range. |
| F08 `graph-and-edit` | Two NOTs in a cycle fail with exact connected port path; inserting initialized Unit Delay passes. Required inputs, unique writers, rates, unit/type mismatches; fan-out, paste/undo IDs and stable ordering. |
| F09 `oracle-and-source-mutations` | Requirements oracle, baseline and back-to-back verdicts separate. Change FanLatch expected tick 3 to 100: both backends fail at tick 3. In a disposable source change cut-out `<=` to `<`: MIL 0 versus C 100 at tick 3/30 ms, under the mutated source digest. Empty/missing/extra samples and partial assertions cannot pass. |
| F10 `calibration` | 870 raw displays 87.0 °C; 800/750 batch succeeds in either row order, one undo restores 900/850; 800/850 fails without changes. No-op overlays retain identity. Paused valid change starts next unprocessed tick, recorded timeline replays, approved expectations preserved. |
| F11 `clock-and-state` | 7 steps at 10 ms produce ticks 0–6; run-through 60 ms gives the same 7 ticks; zero steps gives none; through 0 gives tick 0. Reject stop 15 ms on 10 ms grid; manual 5 ms base hits a 10 ms task at 0/10/20 ms. Pause/step/reset, no repeated commits, overflow/off-grid rejection and common-interval invariance under display decimation. |
| F12 `interface-harness-export` | All three public prototypes match preview. State init and typed fields valid. Renames preserve ID bindings; retypes/removals retain expectations and require repair. Export CMake/CTest builds without Aaron; target assumptions and pointer ownership documented. |
| F13 `worked-functions` | LimitFanDemand inputs [−5,0,42,100,130]→[0,0,42,100,100]; FlagAtBit7 [0x00,0x7F,0x80,0xFF]→[false,false,true,true]; FanLatch temperatures [870,900,880,850,870,880,840], valid [true,true,true,true,false,true,true]→[0,100,100,0,100,100,0]. Interleave a second independent history, reset valid/invalid within band, reject invalid calibration. |
| F14 `scope-chunks` | 10,000 ticks of `(tick mod 32)<16`, chunks 16 and 19, 624 total transitions (312 rising/312 falling); exact native types, sequence/run IDs, no duplicates/gaps; manual-base sample hits, memory growth, no shared memory and backpressure. |
| F15 `workspace-accessibility` | Keyboard insert/connect/navigate, visible focus, meaningful ARIA names/roles, screen-reader smoke check, non-color type/rate cues, compact panel switching, layout persistence/reset. |
| F16 `headless-parity` | Same source and canonical verdicts across GUI/CLI with backend provenance retained; reports separate nondeterministic metadata; exit 1 assertion failure and exit 2 invalid/incomplete/no cases; report command does not rerun. |

## Follow-on work

After P1, create the separate R1–R12 feature specs in [design section 9](design.md#9-follow-on-feature-roadmap). Each must decompose its requirement IDs, define versioned semantics and fixtures, and provide its own implementation/check list before release. ARN-DIAG-001's production-release portion belongs to R9; its ordinary unsupported-construct validation is required in P1. No P2–P4 task is implicitly complete because P1 has an extension point.

## Notes

- All tasks are pending; this repository contains specifications only — no application code, toolchain lockfile or executed P0/P1 evidence exists yet.
- Check commands (`cargo test`, `npm run test:e2e`, `cmake`, `ctest`) describe future required interfaces, not currently verified executables. T01–T04 create the named Cargo targets and npm scripts.
- `npm run test:e2e` must run both Chromium and Firefox; a lane that silently selects one browser does not satisfy the requirement.
- Tests access fixtures through public engine APIs and the editor; function names must not be hard-coded in the engine.
- No milestone gate test is optional. P0 must fully pass (all T01–T04 evidence recorded) before beginning P1; P1 must fully pass before beginning follow-on work.
- R1–R12 follow-on feature specs each require their own decomposed requirements, versioned semantics, acceptance fixtures and implementation task lists before work begins.

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["**T01 — Establish the minimal contracts and scaffold.**"] },
    { "id": 1, "tasks": ["**T02 — Compile and execute the actual generated C vertical slice.**"] },
    { "id": 2, "tasks": ["**T03 — Prove worker failure, cache and offline behavior.**"] },
    { "id": 3, "tasks": ["**T04 — Validate the UI stack and close P0.**"] },
    { "id": 4, "tasks": ["**T05 — Implement the complete P1 semantic engine.**"] },
    { "id": 5, "tasks": ["**T06 — Add transactional project and dictionary editing.**"] },
    { "id": 6, "tasks": ["**T07 — Complete C interfaces, emission and atomic bundles.**"] },
    { "id": 7, "tasks": ["**T08 — Implement harness lifecycle, oracle verdicts and trace transport.**"] },
    { "id": 8, "tasks": ["**T09 — Complete the accessible learner/engineer workspace.**", "**T10 — Add CLI replay, reports and standalone exports.**"] },
    { "id": 9, "tasks": ["**T11 — Run integrated P1 acceptance and record limitations.**"] }
  ]
}
```
