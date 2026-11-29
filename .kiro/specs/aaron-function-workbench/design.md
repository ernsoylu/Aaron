# Aaron function workbench design

Status: proposed specification, reviewed against the [brief](../../../Aaron-Kiro-Spec.md) and [requirements](requirements.md) on 29 November 2026. No implementation or feasibility gate has passed. The [task plan](tasks.md) names the work and required checks; commands there describe future tooling, not existing executables.

## Overview

Aaron is a browser-based model-based design workbench for developing embedded C functions. Users draw typed function graphs on a block diagram canvas, simulate them tick-by-tick using the built-in Reference Interpreter (MIL), generate independently callable C11 source, and verify both backends against authored test cases — all without installing a local toolchain. The P0 milestone establishes a compilable Rust engine, a browser-hosted C toolchain and a validated UI stack; P1 delivers the first complete learner and engineer workflows for the three example functions (`LimitFanDemand`, `FlagAtBit7`, `FanLatch`). Scope decisions and milestone boundaries are detailed in [Section 1](#1-evaluation-and-scope).

## 1. Evaluation and scope

The product has a coherent core: draw a typed function, interpret it, generate independently callable C, and test both against authored expectations. Browser-hosted C compilation is the largest unresolved feasibility dependency. Build that vertical slice before expanding the palette. P1 has three scalar types, one periodic task and the Readable profile. P2 adds controls, richer types and multiple rates; P3 adds optimization and assurance; P4 adds integration adapters.

| Review finding | Resolution |
| --- | --- |
| Design, implementation tasks and requirement traceability were missing. | This design and the linked task plan complete the specification set. |
| Run identity was confused with binary identity; calibration edits demanded recompilation even with unchanged compiled inputs. | Separate semantic, source, build, binary and run identities; runtime overlays invalidate results, not unchanged binaries. |
| A signature change could discard approved expectations. | Preserve authored tests on every regeneration and require binding repair. |
| Scope fixture called all 624 transitions rising edges. | There are 312 rising and 312 falling transitions over ticks 0–9,999. |
| C assertion syntax, header placement and casts could imply unsafe emission. | C11 `_Static_assert`, guarded headers and widening before arithmetic, saturation before narrowing. |
| Nested saturated subtraction was described as algebraically reassociable. | Preserve each operator and its conversion boundary; only the small 10/7/2 fixture establishes the example result. |
| P1 criteria required multiple rates; optimization was inconsistently P2/P3. | P1 has one zero-offset task; multiple tasks/offsets are P2. Size/Speed are P3. |
| Universal byte-identical reports, tag rewrites and independently authored charts ignored metadata and identity changes. | Compare deterministic semantic payloads and source only with identical stable IDs/settings; otherwise compare behavior. |
| Missing worker limits, stale reply handling, import safety and storage failure behavior. | Explicit budgets, revision checks, transactional import/save and recoverable failures. |
| Chart sequencing, numeric conversions, harness lifecycle and release evidence were underspecified. | Contracts below and supporting acceptance IDs fill those gaps; later features have separate gates. |

Changes affect the brief, requirements, design and task references. There are no existing code callers, exports, test fixtures or dependency manifests to update. Existing requirement IDs and Kiro metadata are retained. No implementation, dependency installation or compliance claim is part of this documentation review.

## Architecture

The system comprises a React workspace communicating with a Rust engine compiled to WebAssembly in a dedicated Web Worker, a separate Compiler Worker hosting the browser-pinned Clang/LLD toolchain, an Execution Worker for running compiled test modules in isolation, and a Simulation Worker running the Reference Interpreter. A native CLI shares the same engine crate. All inter-component communication uses versioned message schemas carrying explicit job and revision identifiers. The component diagram, ownership rules and worker lifecycle contracts are covered in [Section 2](#2-components-and-ownership).

## Components and Interfaces

Each component has a defined responsibility boundary: the workspace owns editing, layout, history and result presentation; the Rust engine is authoritative for schema validation, type/unit/rate resolution, scheduling, interpretation and C generation; workers serialize jobs and reject stale or malformed messages. TypeScript message contracts are generated from the same versioned schema as the Rust types. The full interface contracts — message schema, worker cancellation, crash recovery and security allowlists — are defined in [Section 2](#2-components-and-ownership).

## 2. Components and ownership

```mermaid
flowchart LR
  UI[React workspace and document commands] -->|versioned job and revision| E[Rust engine worker]
  UI --> DB[(IndexedDB revisions)]
  E --> V[Validation and typed IR]
  V --> MIL[Reference interpreter]
  V --> C[C emitter and harness generator]
  C --> CW[Compiler worker]
  CW --> EW[Execution worker]
  MIL --> TM[Test results and scope]
  EW --> TM
  CLI[Native CLI] --> V
  TM --> UI
```

The workspace owns editing, selection, layout, history and result presentation. Rust is authoritative for schema, type/unit/rate validation, numeric semantics, scheduling and C generation. TypeScript contracts are generated from the same versioned schema and checked for drift. The reference interpreter executes unoptimized IR. The C emitter uses a small C syntax tree, not Rust syntax tooling or string concatenation for arbitrary expressions.

Use the proposed layout `apps/web`, `crates/aaron-core`, `crates/aaron-wasm`, `crates/aaron-cli`, `fixtures` and `toolchains`. Keep schema, validation, IR, scheduling, interpretation, emission and harness modules inside the core initially. React, strict TypeScript, Mantine, React Flow and the actual `react-dock` package are the intended frontend. Zustand, petgraph and packaging helpers remain optional decisions justified by the P0 prototype; do not add them just to fill an architecture diagram.

The engine worker serializes its jobs; the compiler worker independently serializes compilation. A separate execution worker allows a looping compiled test to be terminated without losing the editor or compiler cache. Native CLI execution uses a child process with time/resource limits. A worker is not itself a security boundary: the compiled module receives only a narrow allowlist of numeric buffers/result functions (and any recorded essential runtime imports), never project storage or network access. Do not execute imported JavaScript, chart source as JavaScript, or project-supplied shell commands.

Each message carries `protocol_version`, `job_id`, `project_revision`, operation and typed payload. Replies add status, diagnostics and artifact identities. Structured diagnostics carry code, severity, model/port/property ID, revision and optional source span. Validate messages at both boundaries. Failed, cancelled or superseded jobs cannot publish into the active revision. A watchdog times out silent crashes/hangs. On cancellation terminate the worker, reject late replies and create a fresh worker before the next job.

## Data Models

The Aaron project document is a schema-versioned canonical JSON structure stored either as a `.aaron` ZIP archive or an equivalent unpacked directory tree, with top-level entries for the manifest, models, dictionaries, test suites, configuration sets and layout. Five layered identity digests — semantic, source, build, binary and run — provide precise traceability from model to compiled artifact to test result. The archive schema and persistence strategy are defined in [Section 3](#3-project-document-and-persistence); the identity model and fingerprint construction are defined in [Section 4](#4-identity-and-transactional-publication).

## 3. Project document and persistence

Use schema-versioned canonical JSON in a `.aaron` ZIP archive and an equivalent unpacked directory:

| Path | Content |
| --- | --- |
| `manifest.json` | Schema version, project ID, document revision, entry function, configuration references and pinned dependencies |
| `models/<id>.json` | Stable function/block/port IDs, ordered interface, connections and parameter references |
| `dictionaries/<id>.json` | Types, raw values, exact scale/bias, units, constraints and C mappings |
| `tests/<suite-id>.json` | Authored cases, stable bindings, initial state, stimuli, calibration events, assertions and provenance |
| `configs/<id>.json` | Numeric/schedule/target/generation settings |
| `layout/<id>.json` | Positions, viewport, panel sizes, open documents and focus; excluded from semantics |

Charts, requirement links, shared libraries and variants extend this schema at their milestones through tested migrations. Results and generated bundles are derived artifacts with their own manifests, not replacements for authored cases. No migration is needed for the first schema; establish the backup/failure path with synthetic prior/newer-version fixtures.

Sort semantically unordered maps/entities by stable ID. Preserve order for arguments, priority lists, bus fields and stimulus sequences. Encode microsecond durations and tick counters as canonical unsigned decimal strings, checked against `u64` in Rust and accessed through `BigInt` in JavaScript. P1 scalar signal values fit ordinary JSON numbers; reject nonintegral or out-of-range integer values. Store scale/bias as canonical decimal strings parsed exactly; physical formatting never changes raw model values.

Import into a temporary revision. Validate archive limits and paths before extraction, then schema, unique IDs, references and semantic limits. Reject traversal/absolute paths, duplicate names, symlinks, encrypted/unsupported entries and archive bombs; do not recursively unpack nested archives. Commit the document only after validation succeeds. Browser export offers an archive download; the unpacked export can be a ZIP containing the directory layout for manual extraction, while CLI writes the directory directly. No browser directory-picker API is required.

IndexedDB saves use one transaction with compare-and-swap on the stored document revision. Another tab's save cannot silently overwrite it. Keep the last committed revision and the unsaved working copy, show storage/quota failure, and offer export or save-as-copy. Backup before migration; a newer schema opens only as an error with its original bytes retained. Layout has separate persistence and identity. Cache the application, engine, compiler, sysroot and runtime assets by pinned digest. Offline operation is supported after a complete successful cache; eviction yields a specific unavailable error.

## 4. Identity and transactional publication

Use SHA-256 over versioned canonical manifests, not concatenated ambiguous fields. Exclude timestamps, profiling, host paths and presentation-only metadata from deterministic identities.

| Identity | Inputs and purpose |
| --- | --- |
| Semantic digest | Validated model with stable IDs, dictionary definitions, interface, block/numeric versions and schedule; excludes layout and per-run overlays |
| Layout digest | View data only; never changes executable behavior |
| Source digest | Exact emitted source/header bytes, including trace comments |
| Build_Fingerprint | Every compiler input, including adapter/harness source, target ABI, compiler/linker/runtime/sysroot digests and flags; known before compilation |
| Binary digest | Exact compiled artifact bytes; verified on cache retrieval |
| Run_Fingerprint | Build identity for C or semantic/engine identity for MIL, backend, descriptor, initial state, vectors, schedule, calibration timeline and oracle revision |

The engine's own version/asset digest is distinct from the fingerprint of a generated program. Native and browser binaries have different build identities; compare their aligned behavioral results, not their binary bytes. Backend identity and report presentation are not required to match across platforms.

Generate into a staging bundle, including headers, sources, source map, interface description, harness descriptor/driver, build instructions and manifest. Publish all at once. Compilation failure belongs to the attempted source revision; never substitute an older successful binary. Keep earlier successful artifacts available with historical/stale labels.

Calibration overlays are runtime data in P1. Reuse a binary if its compiled inputs are unchanged and rerun with the new run identity. When an exported native harness embeds vectors or calibrations, changes to those bytes necessarily change its build identity. Oracle edits change the run; they change the build only if assertions are compiled into the driver. Cache results only when the complete run identity matches.

## 5. Numeric, graph and timing contracts

P1 ports and calibrations are Boolean, `i16` and `u8`. C mappings are `bool` from `<stdbool.h>`, `int16_t` and `uint8_t` from `<stdint.h>`. A target must provide the required widths and a safe signed intermediate of at least 32 bits for P1 integer Add/Subtract; otherwise reject the profile. Guard these assumptions with `_Static_assert` and `<limits.h>` checks.

| Construct | P1 behavior |
| --- | --- |
| Add/Subtract | Inputs have the declared compatible integer type. Widen both before evaluating, then clamp at each output conversion. No reassociation across saturation boundaries. |
| Cast | Explicit integer destination; saturate to its range before narrowing. Boolean conversions use Compare (`!= 0`) or Switch (typed 0/1), not implicit C casts. |
| Saturation | Inclusive typed lower/upper bounds with lower ≤ upper. |
| Compare | Equally typed operands and compatible units; `>=`, `<=`, `!=` yield Boolean. |
| AND/OR/NOT | Boolean ports only; Bitwise AND is `u8` only. |
| Switch | Boolean control, two equally typed/unit-compatible branches; direct feedthrough from all inputs for dependency analysis. |
| Unit Delay | Required typed initial value; saved output on activation, next input staged and committed at the boundary. No input-to-output same-tick dependency. |
| Parameter | Snapshot one validated calibration revision at the start of a tick. |
| Probe | Observes sample hits; does not change algorithm values or introduce production I/O. |

Dictionary range metadata states whether it is a design assertion, diagnostic or calibration bound. Only an explicit Saturation/Cast performs clamping. P1 physical edits invert exact decimal scale/bias (nonzero scale), round nearest ties-to-even, preview raw counts and reject values outside type/calibration bounds. Raw 870 with scale 0.1 and bias zero displays 87.0 °C. The constraint `cut_out < cut_in` validates the entire proposed batch before any write. Reapplying an identical effective overlay is a no-op. Unit-incompatible wiring requires an explicit conversion; metadata alone cannot convert a signal.

Validate per-port direct-feedthrough dependencies, unique writers, required inputs, reference integrity, supported block versions/types and C names before scheduling. Stable semantic IDs break topological ties. A Unit Delay splits read and update phases; it is not scheduled as an ordinary combinational node. Report cycles as connected port paths. P1 rejects multiple tasks/nonzero offsets and unsupported continuous/variable-step requests.

P1 defaults to period 10,000 µs, offset zero and automatic base equal to that period. A manual positive base must divide the period exactly. Tick zero runs after initialization. N steps process `0…N−1`; Run-through T includes time zero and T, rejecting off-grid T. Resume starts at the next unprocessed tick; step never repeats an already committed tick. Reset restores initial state and tick zero under the selected calibration overlay; restoring production defaults is a separate explicit edit.

At each base tick: snapshot inputs/calibration; read saved state and P2 cross-rate buffers; evaluate due tasks; stage state/writes; commit; publish outputs with the tick timestamp. Tasks are due only at `time >= offset` and exact period multiples thereafter. P2 auto base is the GCD of periods and nonzero offsets, with ascending numeric priority then stable ID ordering. Rate Transition reads only values committed strictly before the consumer tick and exposes the source timestamp. This is invariant to coincident task ordering. Counter arithmetic is checked before overflow.

P2/P3 numeric profiles must define division/remainder faults, shifts, narrowing, intermediate widths, fixed-point quantization and nonfinite floating behavior before enabling a block. Runtime faults must be guarded before evaluating an unsafe C expression; reject a production profile lacking a defined fault policy. Optimization is forbidden from changing those boundaries.

## 6. Function interfaces and worked models

The interface editor previews ordered names, types, directions, scalar-return/output-struct choices and ownership. Validate C identifier/reserved-name rules and collisions. P1 supports scalar by-value input/return for pure functions and caller-owned typed structures for stateful functions. Unsupported combinations are diagnosed rather than silently rewritten. Later ABI/storage customization belongs to target profiles.

```c
uint8_t LimitFanDemand(int16_t request_pct);
bool FlagAtBit7(uint8_t value);
void FanLatch_Init(FanLatch_State *state);
void FanLatch_Step(FanLatch_State *state, const FanLatch_In *in,
                   const FanLatch_Cal *cal, FanLatch_Out *out);
```

`FanLatch_State` owns Boolean `previous_command`; `FanLatch_In` has `int16_t temp_raw` and `bool valid`; `FanLatch_Cal` has `int16_t cut_in, cut_out`; `FanLatch_Out` has `uint8_t duty_pct`. `_Init` writes state only. `_Step` reads input/calibration, writes output and updates state. Caller pointers must be non-null, correctly aligned, live for the call and point to nonoverlapping objects; calibration must meet the declared constraints and remain unchanged during the call. Browser/CLI adapters validate their typed buffers before calling; exported native callers own these documented preconditions. No hidden mutable global state, heap, I/O or OS dependency is allowed in the algorithm.

```mermaid
flowchart LR
  L[LimitFanDemand i16 request] --> SAT[Saturate 0 to 100] --> CAST[Cast u8] --> LR[Scalar return]
  B[FlagAtBit7 u8] --> MASK[Bitwise AND 0x80] --> CMP[Compare nonzero] --> BR[Boolean return]
  T[FanLatch temperature and valid] --> DEC[Compare thresholds and Switch]
  CAL[Calibration snapshot] --> DEC
  DELAY[Unit Delay previous command] --> DEC
  DEC --> DUTY[Switch u8 0 or 100]
  DEC -->|stage next command| DELAY
```

FanLatch computes `on = !valid ? true : temp >= cut_in ? true : temp <= cut_out ? false : previous_command`. Publish `on ? 100 : 0` on the current tick, then save `on`. Build this through public blocks, never a special function-name path. The seven independent expectations are `[0,100,100,0,100,100,0]`. A valid reset in the hysteresis band yields zero; invalid data requests 100 even immediately after reset.

The C printer preserves expression grouping and conversion points. Header guards belong in headers. Source maps record model IDs and emitted file spans. State/scratch sizes name the target ABI and measurement method; unavailable compiler-derived sizes remain unmeasured. Default Readable emission uses explicit temporaries and preserves trace points. Production defaults and tunables are distinct; a function with no tunables does not need an empty calibration structure.

## 7. Tests, harnesses and scope

Generate a harness descriptor and typed C adapter with every successful function bundle. The descriptor maps stable port IDs to fields, setup/reset, step invocation, calibration binding, output capture and teardown. Browser drivers read runtime typed vectors. The standalone export contains `src/`, `include/`, generated tests and CMake/CTest support. Use the exact downloadable source bytes in browser and native builds.

Author cases independently of generated files. Each case declares initialized inputs, state/reset, on-grid stimuli, calibration timeline and per-tick expectations. Zero-order hold fills only intermediate stimulus samples. Missing initial inputs are invalid; missing expectations are Unassessed. Extra/missing output ticks or signals are structural failures. Renaming a port with the same ID preserves binding; removing/retyping one marks Needs-repair while retaining all authored values. A generated skeleton is not a passing test.

Each backend gets its own oracle verdict plus a separate model/C comparison. A candidate baseline recorded from a model remains unreviewed until explicitly approved. A shared wrong result cannot pass an independent requirements assertion. Integer, Boolean and fixed-point raw comparisons are exact. Later float checks use declared finite tolerances and explicit NaN/Inf handling. Report actual mismatch count, first/last mismatch ticks, raw/physical values, backend, calibration revision and model/source spans. A gap between failures does not count as additional failures.

Separate immutable execution outcomes (compile error, crash, timeout, cancellation, resource limit, missing samples) from assessment outcomes (pass, fail, unassessed, no cases, binding repair). Stale/historical is a freshness label layered on retained evidence. A suite is a complete behavioral pass only when it has at least one required assertion and all required assertions are assessed and pass. CLI exits are 0 success, 1 assertion failure, 2 invalid/incomplete execution; precedence is 2 over 1 over 0. JSON/JUnit/human reports preserve that distinction. `aaron report` renders stored results without running tests again.

Scope chunks contain run/revision, signal/type ID, sequence, starting tick or explicit ticks, sample-hit flags and native typed values. Encode Boolean transport as canonical bytes 0/1. Transfer ownership of bounded ArrayBuffers and return/reuse them only after consumers finish. Reacquire Wasm views after memory growth. Full-resolution assertions execute before display decimation. Backpressure pauses sample production when the display queue fills; an exceeded run budget stops with Resource-limit instead of quietly dropping assertion data. Optional shared memory is an optimization, not a prerequisite for MIL.

The 10,000-tick Boolean fixture changes at positive multiples of 16 through 9,984: 624 transitions, 312 rising and 312 falling. Chunk sizes 16 and 19 must reconstruct the same samples. In a multirate model, count actual sample hits per probe, not base ticks multiplied by probes.

## 8. Budgets and feasibility experiments

These are proposed acceptance budgets, not measured performance claims. P0 records exact browser builds, OS/hardware, flags, fixture sizes, asset sizes and three cold/three warm repetitions. Record individual measurements and their median; record unsupported peak-memory metrics with a reason. A failed budget requires a documented decision before claiming the gate passed.

| Boundary | Initial budget / gate |
| --- | --- |
| Worker cancellation | UI acknowledges and worker terminates within 1 s; late replies cannot publish |
| Compilation / execution | 120 s per compile; 10 s per automated test case; user-driven simulation is step/run controlled with cancellation |
| Wasm memory | 1 GiB maximum compiler linear memory; 256 MiB engine/execution linear memory; record additional JS/process memory separately |
| Import | 20 MiB compressed, 100 MiB aggregate uncompressed, 10 MiB per entry, 1,000 entries, 64 levels of semantic nesting |
| Project/run | 1,000 blocks and 5,000 edges per P1 function; 100,000 base ticks per automated case; excess requests fail before allocation |
| Scope | At most 4 MiB queued transferable data; chunk maximum 64 KiB with smaller final chunks; backpressure before allocating beyond the limit |
| UI | 100-block/200-edge valid graph and the three example functions; at least 100 scripted interactions, p95 acknowledgement ≤100 ms during compilation |
| P2 scheduling | Use counters if a precomputed hyperperiod table would exceed 10,000 base ticks |
| Compact workspace | Below 900 CSS pixels wide, show one active panel with keyboard-accessible panel switching; retain editing and focus |

| Experiment | Evidence and decision |
| --- | --- |
| E0 Rust/native/Wasm | Load the real generated Wasm in Chromium and Firefox workers; native/Wasm generation agrees on canonical fixtures; retain asset digests and timings. |
| E1 Browser compiler | Pin compiler, linker, sysroot and runtime with licenses/digests. Compile actual emitted C plus harness and execute a passing and intentionally failing vector in both browsers and native C. Record downloads, flags, memory, cold/warm times, headers, runtime imports and offline reload. |
| E2 UI compatibility | Commit lockfile only after React/Mantine/React Flow/react-dock peer compatibility, resize, focus, reload and keyboard paths pass. Record versions and browser evidence. |
| E3 Reliability | Exercise crash, timeout, cancellation, stale messages, offline asset eviction and no shared memory. Compiler-specific isolation prerequisites may block the compiler; MIL must still run. |
| E4 Export/parity | Reopen a project, regenerate and execute CMake/CTest outside Aaron; repeat two-instance and wrong-source/target/cache tests. |

The browser compiler/runtime and exact UI package versions are unresolved until these experiments run. Standard WASI SDK distributions are host toolchains targeting Wasm, not proof of a browser-hosted compiler. The [WASI SDK repository](https://github.com/WebAssembly/wasi-sdk) and [Wasmer browser Clang demonstration](https://wasmer.io/posts/clang-in-browser) support testing a browser distribution rather than assuming the host SDK is sufficient. No competitor benchmark establishes Aaron's memory or latency.

C11 assertion spelling and freestanding assumptions are checked against the [WG14 N1570 draft, sections 6.7.10 and 7.2](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf). The [MISRA C:2025 publisher page](https://misra.org.uk/product/misra-c2025/) confirms that edition; actual guideline enforcement requires licensed materials and build-specific assessment. These selected sources were checked in this review; the full research catalog in the brief was not re-audited.

## 9. Follow-on feature roadmap

Each row names a separate feature spec to write before implementation, dependencies, integration point and required verification. Existing future requirements are preserved; these gates also retain brief capabilities not yet decomposed into individual criteria. No future row is a P1 exit condition.

| Spec / milestone | Scope and dependency | Integration point | Acceptance gate |
| --- | --- | --- | --- |
| R1 `numeric-palette` / P2 | Remaining integer widths, target-gated 64-bit/floats, fixed point, aliases/enums, vectors/arrays/matrices/buses; arithmetic, Boolean reductions, parity XOR, all comparisons, bit fields/shifts/rotates/reinterpretation and DotProduct. Depends on P1 numeric/IR contract. | Dictionary, validator, interpreter, C helpers | Per-operator equations, boundary/fault vectors, fixed-point ties, min-value division/abs, shift limits, float policy; DotProduct wide products ±90,000 sum to zero. Gate transcendental/math-library support by target. |
| R2 `multirate-composition` / P2 | Tasks/offsets, Rate Transition, local tags, selectors/merge/mux/bus/index routing, subsystems, reusable functions/calls/model references and pinned libraries. Depends on P1 scheduler/schema. | Scheduler, resolver, function interfaces | Strictly-prior 10/50 ms fixture, reverse rates, 10/25 ms phase fixture, no implicit crossings, cycle/shape checks, large-hyperperiod counters, library cycle and migration tests. |
| R3 `discrete-controls-tables` / P2 | Delays, edges/latches/sample-hold, counters/timers/debounce/one-shot, enable/trigger/reset; hysteresis, limiter, integrator/derivative/filter, PI/PID and 1D/2D tables with shared axes/prelookup. Depends on R1/R2. | Block definitions, dictionary table editor | Equations, coefficient order, reset/disable priority, initial outputs, anti-windup, inclusive boundaries, interpolation/extrapolation and quantization; optional bounded n-D tables require separate resource fixtures. |
| R4 `core-charts-decisions` / P2 | Typed AST/parser, exclusive states, priorities, junctions, entry/during/exit, after(N), ordered first-match truth/decision tables, pure expression/functions and chart animation. Depends on P1 core and R1 types. | Chart/table editor, IR, enum/switch C lowering | Idle→Active at tick 0, after(3) at tick 3, higher-priority fault, reset priority, action counts, one transition per activation, shadowed/uncovered rows and forbidden AST execution. |
| R5 `dictionary-libraries` / P2 | Local/project/shared dictionaries, governance metadata, pinned references, where-used/rename, configuration presets, tables, units, scaling and ABI mapping. Depends on P1 persistence and R1 types. | Dictionary editor/schema and validation | Atomic revisions, dependency/collision/cycle diagnostics, immutable defaults, raw/physical round trips and external ABI layout checks. |
| R6 `advanced-charts` / P3 | Hierarchy, parallel regions, history, events, entry/exit points, internal/external transitions and bounded microsteps. Depends on R4. | Versioned chart runtime and C lowering | Sequencing fixtures for ancestor priority, ordered writes, history, reset, queue overflow and termination in both engines. |
| R7 `optimization-targets` / P3 | Size/Speed, folding/dead pure code/copy/CSE, bounded inlining/unrolling, lookup specialization and buffer reuse; file/symbol/storage/section/constant policies, target ABI and code replacement. Depends on P2 conformance. | IR passes, emitter and target manifest | Each pass and combination preserves outputs, state, faults, rounding, measurements and sample hits; report eliminated nodes, linked ROM/RAM, stack/state/scratch and measured target cycles; representative Cortex-M build then adopter target checks. |
| R8 `verification-analysis` / P3 | Imported C and mocks, sweeps/partitions/fault injection/temporal/seeded/golden tests, debugger breakpoints/replay/snapshots/cursors, model and C coverage, optional Unity/CMock export, interval/bounded analysis. Depends on P1 harness and P2 semantics. | Test Manager, runner adapters, coverage/source maps | Independent oracles, reproducible seeds/counterexamples, explicit inconclusive results, MC/DC independence pairs and tool limits, exclusions/denominators, historical overlay detection and mocks without MIL. |
| R9 `production-evidence` / P3 | MISRA edition profiles/analyzer adapter, requirement/source traceability, ReqIF, semantic/configuration/variant diffs, immutable baselines, review/audit history and release policy. Depends on P1 identities and R8 evidence. | Evidence store, reports and release gate | Real analyzer report mapped to build/source/model; version-matched links, stale evidence on change, licensed text handling, allowed deviations, missing-evidence gates and reproducible baseline export. |
| R10 `autosar-classic` / P4 | Release-pinned ARXML, runnable/port/type mappings, implicit/explicit sender-receiver access, per-instance state/IRV/calibration memory, later client-server contracts. Depends on R2/R5/R9. | Adapter around portable C | Schema/reference validation and independent tool import; build/link against RTE; no double release; synchronized buffering or proven order for strictly-prior semantics. |
| R11 `a2l-target-runner` / P4 | A2L, matching linked-image symbols, target transport/PIL and optional XCP. Depends on R5/R7/R9. | Exporter and runner adapters | Independent A2L validation, missing/ambiguous symbols rejected, matching-image digests and replay on identified host/emulator/hardware; XCP needs its own stack/protocol tests. |
| R12 `plant-data-exchange` / P4 optional | FMI coupling and MDF/test-data exchange; bounded iteration and other later extensions get their own language spec before use. Depends on R2/R8. | Versioned import/export and co-simulation adapters | Named FMI interface/version and binary targets, communication-point timing and interpolation fixtures, independent data-file round trips and explicit unsupported features. |

## 10. Requirement traceability

Each group below covers all listed base IDs and dotted supporting criteria in its requirement section. P0/P1 fixture IDs are defined in the task plan. Future rows point to roadmap gates and require their own implementation tasks before work begins.

| Requirement IDs | Design section / component | Task or follow-on spec | Acceptance fixture |
| --- | --- | --- | --- |
| ARN-WASM-001 | 2 engine, 8 E0 | T01, T02 | F01 native/Wasm generation |
| ARN-WASM-002 | 2 workers, 8 budgets | T02, T03 | F02 lifecycle and responsiveness |
| ARN-TOOL-001, ARN-TOOL-002 | 2 compiler/runtime, 8 E1 | T02, T03 | F01 real C; F03 cache/offline/faults |
| ARN-UI-001 | 2 UI, 8 E2 | T04 | F04 package/layout prototype |
| ARN-CGEN-001, ARN-EMIT-002 | 4 publication, 5 numeric, 6 emitter | T02, T05, T07 | F01, F05 primitive/grouping, F06 identities |
| ARN-TEST-001 | 4 identities, 7 harness | T02, T03, T08 | F01, F03, F09 oracle separation |
| ARN-PROJ-001, ARN-PROJ-002, ARN-PROJ-003 | 3 persistence | T06 | F07 import/save/migrate/conflict |
| ARN-EDIT-001, ARN-EDIT-002, ARN-EDIT-003 | 2 commands, 3 IDs, 5 validation | T06, T09 | F08 editor/undo/type checks |
| ARN-BLOCK-001, ARN-GRAPH-002, ARN-DIAG-001 | 5 block/graph contracts | T05, T09; R9 production release | F05, F08 graph cycles and invalid constructs |
| ARN-DICT-001, ARN-DICT-002, ARN-DICT-003, ARN-DICT-004 | 3 dictionary, 4 runs, 5 scaling | T05, T06, T08 | F10 atomic calibration and replay |
| ARN-SCHED-001, ARN-TIME-001, ARN-SIM-001, ARN-SIM-002 | 5 tick/commit | T05, T08 | F11 time grid/reset/resume; F10 |
| ARN-CGEN-002 | 6 interface | T07, T09 | F12 prototypes and binding repair |
| ARN-TEST-002, ARN-TEST-003, ARN-TEST-004, ARN-TEST-005, ARN-TRACE-001 | 7 Test Manager | T08, T10 | F09 verdicts/mutations, F12 export |
| ARN-STATE-001, ARN-FIX-001, ARN-FIX-002, ARN-FIX-003 | 6 three functions | T05, T07, T08, T11 | F13 authored vectors/two instances |
| ARN-SCOPE-002 | 7 transport, 8 budgets | T08, T09 | F14 chunk alignment/backpressure |
| ARN-WORK-001, ARN-WORK-002 | 2 UI, 8 compact layout | T09 | F15 keyboard/labels/focus |
| ARN-HEAD-001 | 2 CLI, 7 reports | T10, T11 | F16 CLI/browser and exit codes |
| ARN-ROUTE-002, ARN-SCHED-003 | 5 scheduling, 9 R2 | R2 | Cross-rate/phase/tag fixtures |
| ARN-MATH-002, ARN-BLOCK-002 | 5 numeric, 9 palette | R1, R2, R3, R4 | Full released catalog conformance |
| ARN-CHART-001, ARN-CHART-002 | 9 core charts | R4 | Chart activation/action-order fixtures |
| ARN-DICT-005 | 3/5 dictionary, 9 types | R1, R5 | Fixed-point/shape/library/float fixtures |
| ARN-CGEN-003 | 9 optimization | R7 | Pass equivalence and target measurements |
| ARN-COV-002, ARN-VERIFY-001 | 7 evidence, 9 verification | R8 | Coverage pairs, mocks, bounded counterexamples |
| ARN-MISRA-001, ARN-TRACE-002, ARN-BASE-001 | 4 provenance, 9 production | R9 | Analyzer adapter, baseline/review/evidence gates |
| ARN-CHART-003 | 9 extended charts | R6 | Hierarchy/history/queue sequencing |
| ARN-AUTO-001 | 9 Classic adapter | R10 | Independent import, RTE build and replay |
| ARN-A2L-001 | 9 A2L | R11 | Linked-symbol consistency and external validation |
| ARN-ADAPT-001 | 9 adapters | R11, R12 | Target replay and optional exchange fixtures |

## 11. Specification review checks

The documentation review verified 259 unique criterion IDs and 56 register/traceability groups, preserving all 52 original register IDs (including the brief's 16 anchor requirements). All four documents' local links/anchors, criterion numbering, code fences and trailing whitespace checks passed. The 16 planned fixture references resolve within the task plan.

Independent arithmetic checks confirmed the three worked examples, 312 rising plus 312 falling scope transitions, the strictly-prior multirate values, saturated nested subtraction, DotProduct cancellation and the fixed-point multiplication example. These are checks of specification expectations, not executions of Aaron or proof of model/C parity. Browser/compiler compatibility, resource budgets, UI accessibility and production evidence remain untested implementation gates. The full external research catalog was not revalidated.

## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system — essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

The requirements document expresses several universally quantified properties. Each is listed here as a testable correctness property; the numeric/graph contracts that make them precise are in [Section 5](#5-numeric-graph-and-timing-contracts).

### Property 1: Model/C agreement for integer arithmetic

*For any* supported binary expression with two valid integer operands, the value computed by the Reference_Interpreter shall equal the value computed by the compiled C function for the same inputs.

**Validates: Requirements 6.5**

### Property 2: Project document round-trip

*For any* valid project document, serializing then deserializing shall produce a project with identical stable IDs, signal types, calibration values and test expectations.

**Validates: Requirements 8.10**

### Property 3: Instance isolation invariant

*For any* interleaved call sequence of two stateful function instances with any valid input streams, the trace of instance A shall equal the trace produced when instance A runs alone with the same inputs.

**Validates: Requirements 17.4**

### Property 4: Calibration overlay idempotence

*For any* valid calibration set, applying the same overlay twice shall produce the same calibration state as applying it once.

**Validates: Requirements 11.10**

### Property 5: Serialization-order independence

*For any* graph deserialized with node entries in a different serialized order but with identical stable IDs, the C_Generator shall produce byte-identical C source and the Reference_Interpreter shall produce identical traces.

**Validates: Requirements 13.5**

### Property 6: Layout-independence of generation

*For any* block diagram where only block positions change without altering typed port connections, the C_Generator shall produce byte-identical C source on the next generation.

**Validates: Requirements 9.9**

### Property 7: Hysteresis MIL/C agreement

*For any* input sequence satisfying the hysteresis rule, MIL and compiled-C shall agree on `duty_pct` at every tick.

**Validates: Requirements 21.10**

## Error Handling

Error handling applies a consistent set of principles across all components:

- **Preserve the last good artifact.** A failed generation, compilation, import or save never discards the previously published bundle or committed project revision. Failed attempts attach diagnostics to their own revision and leave the prior artifact available with a stale label if inputs have since changed.
- **Structured diagnostics.** Every engine error carries a code, severity, model/port/property ID, project revision and optional source span. Workers surface these through the versioned message schema; the UI routes them to the correct navigable location. Errors from unsupported constructs, graph cycles and type mismatches all follow this format.
- **Transactional writes.** IndexedDB saves and dictionary batch commits are atomic. A failed mid-write leaves the last committed revision intact. Import validation runs entirely against a temporary copy before the working document is touched.
- **Worker crash and timeout recovery.** A watchdog detects silent hangs. On crash or timeout the workspace terminates the worker, fails its active job, retains queued job identities, and restarts a fresh worker. Late replies from terminated workers are rejected and cannot publish into the active revision.
- **Explicit unavailable states.** Toolchain unavailability, offline asset eviction and storage quota failures each produce a specific named status rather than a silent fallback. MIL simulation continues independently when the compiler worker is unavailable.

Detailed error contracts for each component are covered in [Section 2](#2-components-and-ownership) (workers), [Section 3](#3-project-document-and-persistence) (persistence and import) and [Section 7](#7-tests-harnesses-and-scope) (test execution outcomes).

## Testing Strategy

The testing strategy combines example-based unit tests for specific behaviors and property-based tests for universal invariants; both are necessary.

**Unit and integration tests** verify concrete scenarios: the three P1 fixture functions (`LimitFanDemand`, `FlagAtBit7`, `FanLatch`) against their hand-derived vectors; worker lifecycle (cancellation, crash, stale message rejection); archive import validation; scope chunk reconstruction for the 10,000-tick Boolean fixture with chunk sizes 16 and 19; and UI layout persistence across resize, focus change and reload.

**Property-based tests** verify the universally quantified properties in the [Correctness Properties](#correctness-properties) section above. Each property test must run a minimum of 100 iterations with a property-based testing library appropriate to the target language (e.g., `proptest` for the Rust engine, `fast-check` for TypeScript UI contracts). Each test must reference its design property: **Feature: aaron-function-workbench, Property N: \<property text\>**.

**Dual-backend verification** runs every authored test case against both MIL and compiled-C independently. A shared wrong output fails both checks independently. Model/C comparison is a separate assertion layered on top of the per-backend oracle check.

**Feasibility experiments** (E0–E4 in [Section 8](#8-budgets-and-feasibility-experiments)) each have required exit evidence: recorded browser builds, compiler identities, asset sizes, cold/warm timing measurements and pass/fail results for a known failing vector. A budget miss must be documented before the milestone gate is claimed.

**CLI parity** requires the headless `aaron test` command to produce the same pass/fail verdicts as the browser Test Manager for the same project, vectors and calibration revision, verified by the fixture functions in the CI pipeline.

Detailed harness generation, test authoring rules, verdict taxonomy and scope transport testing are covered in [Section 7](#7-tests-harnesses-and-scope).
