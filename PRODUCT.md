# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

**Primary: the automotive / embedded controls engineer.** They design a periodic C function as a block diagram, control its C interface, timing, data representation and calibrations, regenerate it reproducibly, test it against independent vectors, and export evidence for integration into a larger software component. When needs conflict, the UI favours this user: precision, density, and exposed detail over hand-holding.

**Secondary: the student / learner.** They draw a function, watch it run one tick at a time, read the generated C and test it without owning hardware. They use the same workbench; tutorials, templates and safe defaults are layered on top, never by hiding the engineer's controls.

## Product Purpose

Aaron is a browser-based model-based design workbench for developing embedded C functions. It exists so that designing, simulating, generating and testing a fixed-rate controller function needs no install and no hardware. Success is a function whose model, generated C and exported tests produce the same results in the browser, natively and outside Aaron, reproducibly.

## Positioning

A familiar, browser-native alternative to the Simulink / Embedded Coder workflow. Aaron deliberately follows that tool family's conventions (ribbon, block library by category, Properties inspector, Test Manager, requirements and traceability matrix) so engineers feel at home, but never uses MathWorks names, branding, icons or proprietary content.

What a neighbouring tool cannot truthfully copy: one Rust engine is the semantic authority, compiled both to Wasm (in the browser) and as a native CLI, so browser simulation, C generation and headless replay are the same code, with deterministic, byte-reproducible output.

## Operating Context

- Runs locally in a desktop browser (Chromium, Firefox); editing, simulation, generation and browser C testing work offline after assets are cached.
- Projects are `.proj` manifests with model, data dictionary, test suite and requirement files; saved to IndexedDB, exported as a `.zip` or unpacked directory for Git.
- Workflow: model the function, set dictionary entries and calibrations, simulate tick by tick, generate C, author vectors in the Test Manager, run MIL (browser) and SIL (native CLI), link requirements to blocks and test cases.
- The authoritative product and acceptance contract is `.kiro/specs/aaron-function-workbench/` (requirements, design, tasks) and `Aaron-Kiro-Spec.md`.

## Capabilities and Constraints

- Fixed-step, single-rate (P1) discrete execution; a new project has one 10 ms task. Multi-rate, charts, hierarchy arrive in P2; verification and production evidence in P3; AUTOSAR Classic / A2L adapters in P4.
- Terminology to keep: model, block, port, signal, tick, data dictionary, parameter, calibration, test suite, case, stimulus, expected values (baseline), verdict, requirement, implements / verifies links, traceability matrix, MIL / SIL.
- Stack is fixed by the spec: Vite, React with strict TypeScript, Mantine, React Flow, `react-dock`; Rust core compiled to Wasm and native.
- Claims about MISRA, ISO 26262, qualification or certification are not made; evidence states (Unassessed, Incomplete, Findings open, Reviewed for this build/profile) are shown instead.

## Brand Commitments

- Name: **Aaron** (UI title "Aaron Workbench").
- Intended to be a public, open tool for learners and engineers.
- No MathWorks marks or names in the product UI; conventions only.

## Evidence on Hand

- Hand-derived worked functions and vectors: `LimitFanDemand`, `FlagAtBit7`, `FanLatch` (`Aaron-Kiro-Spec.md` §12, `fixtures/`).
- Recorded evidence reports: `docs/p0-evidence-report.md`, `docs/p1-evidence-report.md`.
- No users, customers, testimonials, benchmarks, pricing or licence terms exist yet; future work must not invent them.

## Product Principles

1. **The engineer's precision first.** Expose types, rates, ticks, IDs and diagnostics; don't hide detail to look simpler. Learners are served by guidance on top, not by removal.
2. **Familiar where it helps, honest where it differs.** Follow established MBD conventions engineers already know; never imitate another vendor's identity.
3. **One truth, reproducible.** Model, generated C and tests agree everywhere; the UI shows which backend, build and run produced a result.
4. **Evidence over assertion.** Show verdicts, missing links and unassessed states plainly; never imply a check passed that didn't run.
5. **Local and offline by default.** No account, no server dependency for the core loop.

## Accessibility & Inclusion

Required by the spec (ARN-WORK-001/002): keyboard-only block insertion, port connection and panel navigation; screen-reader labels; readable contrast (WCAG AA); redundant, non-colour type and rate cues; a compact layout below 900 CSS px.
