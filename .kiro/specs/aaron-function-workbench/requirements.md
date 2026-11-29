# Requirements Document

**Status:** Specification only; no application, toolchain lockfile or executed P0/P1 evidence exists yet. [Design and review](design.md) and [implementation tasks](tasks.md) complete the specification set. The [brief](../../../Aaron-Kiro-Spec.md) supplies product intent and independent fixtures; these criteria define acceptance. P2–P4 criteria are follow-on scope, not P1 commitments.

Every criterion has a stable ID. Original register IDs are preserved; dotted IDs (for example `ARN-WASM-001.02`) identify supporting criteria under the section's primary ID. These suffixes are identifiers, not numbers to renumber when inserting text. The register and design traceability rows include their supporting criteria.

## Introduction

Aaron is a browser-based model-based design workbench for developing embedded C functions. It serves two primary audiences who share the same canvas, engine and project format.

**Learner journey.** A student draws a function as a block diagram on the browser canvas, runs it tick by tick in the built-in simulator, reads the generated C source, authors test cases, and verifies behavior against expected values — all without owning hardware or installing a local toolchain. The browser provides the simulator, the C compiler and the test runner.

**Automotive engineer journey.** An engineer controls the precise C interface (prototype, argument order, pointer policy, state ownership, calibration binding), assigns functions to fixed periodic tasks, defines calibration parameters with physical units and raw/physical scaling, generates reproducible C source, runs the same input vectors against both the model and the compiled binary, and exports a generation and test evidence bundle ready for integration into a larger software component.

### Milestones

| Milestone | Scope | Key exit evidence |
|-----------|-------|-------------------|
| **P0 — Feasibility** | Rust engine as native binary and browser Wasm; browser C compilation in a worker; pinned UI framework combination. | Recorded build fingerprint, compiler identity, cold/warm compile times, downloaded asset sizes, peak memory when measurable, browser versions and a real failing test vector. |
| **P1 — First Usable Workbench** | Complete learner and engineer workflows for `LimitFanDemand`, `FlagAtBit7` and `FanLatch`. Single-rate runner, dictionary editor, C preview and download, generated harnesses, Test Manager and headless CLI replay. | A clean browser passes the hand-written vectors from spec brief section 12 in both MIL and compiled-C. An intentional wrong expectation fails at the correct tick. A reopened or regenerated project reproduces expected results. |
| **P2 — Embedded Controls Suite** | Full block palette, integer and fixed-point math, multi-rate scheduling, dictionary libraries, lookup tables, discrete controls, Aaron Charts, decision tables, model hierarchy and reusable components. | Each released construct has a reference definition, working editor, native and browser execution paths, generated C, diagnostics and boundary tests. |
| **P3 — Verification and Production Engineering** | Advanced charts, optimization/target profiles, imported C tests, structural coverage, MISRA C:2025 assessment, bounded analysis, traceability, baselines, variants and production evidence bundles. | Reproducible evidence bundle for a named model, compiler, target and guideline profile. |
| **P4 — Automotive Integration** | Classic AUTOSAR SWC export, A2L measurement/calibration export, optional plant co-simulation and test-data exchange. | A representative SWC imports into a named integration tool, builds against its RTE contract and replays the agreed vectors. |

### P0/P1 Boundary and Observable Failure Cases

**P0 is blocked and must not advance to P1 if any of the following are true:**

- The Rust Engine fails to compile to a WebAssembly module that loads and executes inside a browser Web Worker on the two supported browser targets (desktop Chromium and Firefox).
- The browser Clang/LLD toolchain fails to initialize, compile emitted C bytes, or execute the resulting binary in a worker.
- The pinned React, Mantine, React Flow and react-dock combination fails to render resizable edge docks, tabbed documents and block diagram nodes together without layout failure on resize, focus change or reload.
- No generated function produces a real failing test vector that is correctly captured and reported.
- The build manifest cannot record source digest, compiler identity, target, flags, cold/warm compile times and peak memory when measurable (otherwise an explicit unavailable reason) from a single P0 run.

**P1 is blocked and must not advance to follow-on work if any of the following are true:**

- Any of the seven FanLatch expected duty values from spec brief section 12 differ between MIL and compiled-C on a clean browser session.
- The Test Manager fails to identify the first diverging tick when an expected value is deliberately changed.
- A reopened project, a second browser instance, or a regeneration produces different MIL or compiled-C outputs for the same vectors and calibration revision.
- The headless CLI cannot reproduce the same pass/fail result as the browser Test Manager for the same project, vectors and calibration revision.
- Interleaved calls to two FanLatch instances produce a different trace than when each runs in isolation with the same inputs.

## Glossary

- **Aaron**: The browser-based model-based design workbench. Top-level system name used in EARS criteria.
- **Engine**: The Rust core compiled to WebAssembly (or as a native binary for the CLI). Performs schema validation, type and rate resolution, scheduling, interpretation and C generation.
- **Editor**: The React Flow–based block diagram canvas. Handles block placement, port connections, wire routing and viewport management.
- **Inspector**: The right-side panel displaying typed properties for the selected block, port or dictionary entry.
- **Workspace**: The browser UI shell owning docked panels, tabbed documents, layout persistence and keyboard focus.
- **Project**: A versioned `.aaron` archive (or unpacked directory for Git) containing the manifest, models, dictionaries, test suites, layout data and config sets.
- **Scheduler**: The Engine component that derives the deterministic task schedule from task periods, phase offsets and direct-feedthrough dependencies.
- **Reference_Interpreter**: The unoptimized Rust interpreter that evaluates the validated IR one tick at a time for MIL simulation.
- **C_Generator**: The Engine component that emits C11 source, headers, explicit-width type declarations and static assertions from validated IR.
- **C_Emitter**: The C-specific syntax tree and printer used by C_Generator. Preserves operator grouping, explicit conversions and model trace IDs.
- **Harness_Generator**: The Engine component that derives a typed C test driver from the generated function interface and dictionary metadata.
- **Compiler_Worker**: The dedicated Web Worker that lazy-loads the pinned Clang/LLD toolchain and compiles emitted C.
- **Execution_Worker**: A separately terminable worker that executes the compiled test module under memory/time limits.
- **Block**: A versioned block definition evaluated by the Engine; it is not a separate service.
- **Simulation_Worker**: The Web Worker running the Reference_Interpreter and streaming bounded, typed scope samples to the UI.
- **Test_Manager**: The browser UI component for authoring, running and reviewing test suites against MIL and compiled-C backends.
- **Scope**: The signal recording subsystem capturing typed samples per tick, delivered to the UI via transferable ArrayBuffers.
- **Dictionary**: The shared store for signal types, units, scaling, calibrations, enumerations, stable IDs and C mapping metadata.
- **Build_Fingerprint**: SHA-256 of a versioned canonical manifest of all compilation inputs: generated source/headers, compiled harness/adapter, target ABI, compiler/linker/runtime/sysroot identities and flags. Available before compilation; the resulting binary has a separate digest. A source digest alone is not a build fingerprint.
- **Run_Fingerprint**: SHA-256 of the build identity (or MIL engine/semantic identity), backend, numeric/schedule configuration, initial state, harness descriptor, vectors, calibration revision/timeline and oracle revision. Timing measurements and wall-clock timestamps are excluded.
- **MIL**: Model-in-the-loop execution using the Reference_Interpreter against the unoptimized model.
- **SIL**: Software-in-the-loop execution using the same generated C sources compiled for a named host configuration.
- **CLI**: The native Rust `aaron` command-line interface sharing the Engine with the browser build.
- **Tick**: One base execution step. Automatic mode uses the greatest common divisor of task periods and nonzero offsets; a valid manual base may be a smaller exact divisor. Task activation occurs only on its sample hits.
- **Task**: A periodic execution unit with a declared period in integer microseconds and a phase offset. The initial project contains one default 10 ms task.
- **LimitFanDemand**: The P1 pure-calculation example function: clamps an `i16` request to [0, 100] and returns a `u8`.
- **FlagAtBit7**: The P1 pure bit-operation example function: takes a `u8`, masks bit 7 with `0x80` and returns whether the result is nonzero.
- **FanLatch**: The P1 stateful 10 ms example function: hysteresis controller producing 0% or 100% duty based on raw temperature, a validity input and a saved previous command.

## Requirements

### Requirement 1: P0 — Rust Engine Native and Wasm Build

**User Story:** As a developer, I want to compile the Aaron Engine as both a native Rust binary and a browser WebAssembly module, so that the core algorithm code is verified in CI and available inside the browser without a server round-trip.

#### Acceptance Criteria

1. [ARN-WASM-001] THE Engine SHALL compile as a native Rust binary and as a WebAssembly module targeting the browser using a pinned toolchain whose identity and version are recorded in the build manifest.
2. [ARN-WASM-001.02] WHEN the native Engine binary runs a validate-and-generate job for a minimal typed function, THE Engine SHALL complete the job and emit its source digest, function name, target identifier and generation time to stdout.
3. [ARN-WASM-001.03] WHEN the Wasm Engine module loads in a browser Web Worker on supported targets (desktop Chromium and Firefox), THE Engine SHALL initialize without trapping and report its engine version and asset digest to the host.
4. [ARN-WASM-001.04] IF the Wasm module fails to load or traps during initialization, THEN THE Workspace SHALL display a distinct unavailable-engine error and not proceed to any dependent feature.
5. [ARN-WASM-001.05] THE Engine SHALL record and expose cold load time (first initialization) and warm load time (reload from cache) for the Wasm module in each supported browser.
6. [ARN-WASM-001.06] WHEN the same supported model, stable IDs, configuration and engine version are evaluated natively and in Wasm, THE Engine SHALL produce byte-identical generated source and canonical semantic results, excluding host measurements and diagnostic presentation metadata.

### Requirement 2: P0 — Worker Architecture and Job Lifecycle

**User Story:** As a developer, I want simulation, C generation and C compilation to run in isolated Web Workers with cancellation and progress reporting, so that the UI thread remains responsive and jobs can be safely terminated.

#### Acceptance Criteria

1. [ARN-WASM-002] WHEN Aaron starts a simulation, generation or compilation job, THE Workspace SHALL route the job to a dedicated named Web Worker and return control to the UI thread immediately.
2. [ARN-WASM-002.02] WHEN a job is cancelled, THE Workspace SHALL mark it cancelled and terminate its worker within 1 second, discard late replies and start a fresh worker for subsequent queued jobs.
3. [ARN-WASM-002.03] WHEN a worker job completes, THE Workspace SHALL deliver its result, structured diagnostics and job ID to the calling UI component via a versioned message schema.
4. [ARN-WASM-002.04] IF a worker terminates unexpectedly, THEN THE Workspace SHALL detect the termination, report a distinct crash status and preserve the last successful result for the affected function.
5. [ARN-WASM-002.05] WHILE generation or compilation runs for the design reference fixture, THE Workspace SHALL acknowledge at least 95% of scripted UI interactions within 100 ms on the recorded reference machine, measured over at least 100 interactions in each supported browser.
6. [ARN-WASM-002.06] WHEN multiple jobs are queued for the same worker, THE Workspace SHALL serialize them in submission order and report each job's status independently.
7. [ARN-WASM-002.07] WHEN a worker result arrives, THE Workspace SHALL validate its protocol version, job ID and input revision, reject malformed messages and prevent stale results from replacing the active revision.
8. [ARN-WASM-002.08] WHEN a worker crashes or times out, THE Workspace SHALL fail its active job, retain queued job identities and restart the worker before continuing; completed artifacts SHALL remain inspectable with their original revision.

### Requirement 3: P0 — Browser C Toolchain

**User Story:** As a developer, I want a pinned, browser-capable Clang/LLD C toolchain available as a lazy-loaded asset, so that generated C can be compiled and executed in the browser without requiring a server or a local installation.

#### Acceptance Criteria

1. [ARN-TOOL-001] WHEN the user first requests a compiled-C result, THE Compiler_Worker SHALL download the pinned Clang/LLD toolchain, record its version identity, download size, required response headers and cache behavior, and report these measurements to the build manifest.
2. [ARN-TOOL-001.02] WHEN the toolchain is unavailable or fails to initialize, THE Compiler_Worker SHALL report a distinct toolchain-unavailable status that the Test_Manager presents to the user, and Aaron SHALL allow native host testing to progress independently.
3. [ARN-TOOL-001.03] WHEN the toolchain has been cached and Aaron reloads offline, THE Compiler_Worker SHALL initialize from the cached assets without a network request.
4. [ARN-TOOL-001.04] THE Compiler_Worker SHALL record cold compile time, warm compile time and peak memory when measurable for P0 baseline reporting.
5. [ARN-TOOL-001.05] WHEN the Compiler_Worker compiles emitted C, THE Compiler_Worker SHALL pass the pinned explicit flags and sysroot to the compiler invocation and include both in the Build_Fingerprint.
6. [ARN-TOOL-001.06] THE Compiler_Worker SHALL enforce the recorded compile timeout and memory limits from the design budget, and report timeout or resource-limit outcomes separately from compile errors and toolchain unavailability.
7. [ARN-TOOL-002] WHEN a native build compiles the same generated source with the host Clang or GCC as an independent check, THE CLI SHALL record the native result and report any behavioral difference against the browser result.
8. [ARN-TOOL-001.08] WHEN a compiled module executes, THE Execution_Worker SHALL enforce a separate execution timeout, cancellation and memory budget, accept only allowlisted runtime imports and expose no project storage or network capabilities to the module.
9. [ARN-TOOL-001.09] WHEN toolchain assets are installed, THE Workspace SHALL verify their pinned digests and record compiler, linker, sysroot and runtime versions and redistribution licenses; missing or corrupt assets SHALL yield Toolchain-unavailable without substituting a different compiler.
10. [ARN-TOOL-001.10] WHEN offline assets are incomplete or evicted, THE Workspace SHALL identify the missing assets and preserve the project; successful native testing SHALL NOT satisfy the browser compiled-C gate.

### Requirement 4: P0 — UI Toolkit Integration

**User Story:** As a developer, I want to verify that the pinned React, Mantine, React Flow and react-dock package combination renders resizable workspace panels, tabbed diagrams and block diagram nodes together without layout failure, so that the P0 prototype confirms the technology stack before P1 feature investment.

#### Acceptance Criteria

1. [ARN-UI-001] WHEN the P0 UI prototype loads in the supported browsers, THE Workspace SHALL render resizable edge docks using react-dock, tabbed documents, a React Flow block diagram canvas and Mantine form controls without layout failure, missing paint or console errors.
2. [ARN-UI-001.02] WHEN a user resizes a docked panel, THE Workspace SHALL update panel dimensions smoothly and preserve React Flow viewport scale and position.
3. [ARN-UI-001.03] WHEN a user changes browser focus to another tab and returns, THE Workspace SHALL restore the layout and preserve any unsaved diagram state.
4. [ARN-UI-001.04] WHEN a user reloads the page, THE Workspace SHALL restore the persisted panel layout and open document tabs.
5. [ARN-UI-001.05] THE Workspace SHALL prove peer-dependency compatibility for the pinned package versions in a lockfile-committed test application.
6. [ARN-UI-001.06] WHERE shared memory is unavailable, THE Workspace SHALL use the normal transferable ArrayBuffer scope path; if the selected compiler runtime requires cross-origin isolation, THE Workspace SHALL report that separate compiler prerequisite as unavailable.

### Requirement 5: P0/P1 — C Generation — Atomic Bundle and Determinism

**User Story:** As a developer and automotive engineer, I want the C generator to produce a complete, compilable function bundle — source, header, interface description, harness and digests — in a single atomic generation, so that every downstream consumer receives a consistent, traceable artifact.

#### Acceptance Criteria

1. [ARN-CGEN-001] WHEN a user generates any supported selected function, THE C_Generator SHALL publish its C source, header, interface description, harness and matching Build_Fingerprint digest in one successful generation, making all outputs available together or none.
2. [ARN-CGEN-001.02] WHEN emitting a C bundle, THE C_Generator SHALL place include guards and prototypes in headers, use explicit-width types and C11 `_Static_assert` declarations for target assumptions, and link emitted statements to model IDs through comments and a source map.
3. [ARN-CGEN-001.03] WHEN C_Generator emits a stateless function, THE C_Generator SHALL produce the selected scalar-return or output-structure prototype with no instance state.
4. [ARN-CGEN-001.04] WHEN C_Generator emits a stateful function, THE C_Generator SHALL produce `_Init` and `_Step` entry points and a caller-owned state struct; functions with tunables SHALL access caller-owned calibration data through a const-qualified pointer.
5. [ARN-CGEN-001.05] WHEN generating a bundle, THE C_Generator SHALL report state and scratch sizes for the named target ABI, identify whether computed or compiler-measured, and mark unavailable measurements explicitly.
6. [ARN-CGEN-001.06] IF generation fails, THEN THE C_Generator SHALL preserve the prior published bundle and its identity, attach diagnostics to the attempted revision and mark the prior bundle stale if it no longer matches the project.
7. [ARN-CGEN-001.07] WHEN all semantic inputs, stable IDs, generation settings and compilation inputs are unchanged, THE C_Generator SHALL produce byte-identical source and an identical Build_Fingerprint; timestamps and measurements SHALL be stored outside deterministic content.

### Requirement 6: P0/P1 — C Emitter Grouping and Traceability

**User Story:** As a developer, I want the C emitter to preserve operator grouping, typed conversions, symbol identity and model trace IDs in every emitted expression, so that the generated source is unambiguous, auditable and produces the same result as the model interpreter.

#### Acceptance Criteria

1. [ARN-EMIT-002] WHEN the C_Emitter prints a supported expression, THE C_Emitter SHALL preserve grouping via explicit parentheses, typed conversions at every type boundary, stable symbol names and a model element ID in a source-map comment.
2. [ARN-EMIT-002.02] WHEN emitting `a − (b − c)`, THE C_Emitter SHALL preserve the inner subtraction and each declared saturation point; for `a=10, b=7, c=2`, MIL and compiled C SHALL return 5. Reassociation SHALL NOT be assumed valid for saturating arithmetic.
3. [ARN-EMIT-002.03] WHEN emitting P1 integer arithmetic, THE C_Emitter SHALL widen operands before evaluating the operation, clamp before narrowing and preserve each block conversion boundary; a cast after signed overflow SHALL NOT be accepted as protection.
4. [ARN-EMIT-002.04] WHEN Aaron generates `LimitFanDemand` and runs it with inputs `[−5, 0, 42, 100, 130]`, both MIL and compiled-C backends SHALL return `[0, 0, 42, 100, 100]` for each input.
5. [ARN-EMIT-002.05] FOR ALL supported binary expressions with two valid integer operands, the value computed by the Reference_Interpreter SHALL equal the value computed by the compiled C function for the same inputs (model/C agreement property).

### Requirement 7: P0/P1 — Compiled-C Test Execution

**User Story:** As a user, I want to run a test case against compiled C, receive a result that identifies the compiler and target, and have the system rebuild automatically whenever the source changes, so that I always know which binary produced a given result.

#### Acceptance Criteria

1. [ARN-TEST-001] WHEN a user runs compiled-C tests, THE Compiler_Worker SHALL compile or retrieve the matching Build_Fingerprint artifact and THE Execution_Worker SHALL execute it, recording compiler, target, binary digest and run identity.
2. [ARN-TEST-001.02] WHEN retrieving a compiled artifact, THE Compiler_Worker SHALL match the complete Build_Fingerprint and verify its stored binary digest; cached test results SHALL additionally match the Run_Fingerprint.
3. [ARN-TEST-001.03] WHEN the C source changes, THE Compiler_Worker SHALL invalidate any cached binary with a different fingerprint and start a new compile job.
4. [ARN-TEST-001.04] WHEN only runtime calibration data changes, THE Test_Manager SHALL invalidate dependent verdicts and rerun with the new Run_Fingerprint while reusing the unchanged binary; changes to compiled fixture data, headers, adapter or harness source SHALL change the Build_Fingerprint and require compilation.
5. [ARN-TEST-001.05] IF the C source contains a compile error, THEN THE Compiler_Worker SHALL report a compile-failed status with the compiler diagnostic, preserve the last successfully compiled binary for inspection and not execute any binary under the failing source revision.

### Requirement 8: P1 — Project Format and Persistence

**User Story:** As a user, I want to create, save, reopen and export Aaron projects, with autosave protecting against data loss and atomic operations keeping the project consistent, so that my work survives browser sessions and can be version-controlled.

#### Acceptance Criteria

1. [ARN-PROJ-001] WHEN a user creates a new project, THE Workspace SHALL initialize a versioned `.aaron` archive with a manifest, an empty model, an empty dictionary and a default 10 ms task, and assign stable IDs to all entities.
2. [ARN-PROJ-001.02] WHEN a user saves a project explicitly, THE Workspace SHALL commit its document revision atomically to IndexedDB and report the saved revision, timestamp and schema version; file download SHALL remain an explicit export operation.
3. [ARN-PROJ-002] WHILE a project is open, THE Workspace SHALL autosave atomically to IndexedDB after each semantic change and display the current save and recovery status.
4. [ARN-PROJ-001.04] WHEN another browser tab commits a revision of the same project, THE Workspace SHALL detect the conflict before overwriting storage, retain both versions for recovery and offer reload or save-as-copy.
5. [ARN-PROJ-001.05] WHEN a user imports a project file, THE Workspace SHALL validate the archive schema, check that all references resolve, enforce archive size limits and preserve the last successfully opened project if validation fails.
6. [ARN-PROJ-001.06] IF an import or build fails or is cancelled, THEN THE Workspace SHALL keep the last usable project version intact and not leave the project in a partially updated state.
7. [ARN-PROJ-001.07] WHEN a user exports a project, THE Workspace SHALL write an unpacked directory suitable for Git version control in addition to the `.aaron` archive format.
8. [ARN-PROJ-003] WHEN a schema migration is required on project open, THE Workspace SHALL back up the original archive, run the tested migration and report a migration-failed error without overwriting the backup if any step fails.
9. [ARN-PROJ-001.09] WHEN a project encounters a newer schema version it does not recognize, THE Workspace SHALL report a distinct newer-schema error and not attempt to open or modify the file.
10. [ARN-PROJ-001.10] FOR ALL valid project documents, serializing then deserializing SHALL produce a project with the same stable IDs, signal types, calibration values and test expectations (round-trip property).
11. [ARN-PROJ-001.11] WHEN importing an archive, THE Engine SHALL reject absolute/traversal paths, duplicate entries or IDs, unsafe links, unresolved references, unsupported versions and entries exceeding the documented compressed/uncompressed/count limits before changing the open project.
12. [ARN-PROJ-001.12] IF storage quota or a transaction fails, THEN THE Workspace SHALL retain the last committed revision, label unsaved changes and allow an explicit recovery export.
13. [ARN-PROJ-001.13] WHEN a complete asset cache is available offline, THE Workspace SHALL support editing, saving, reopening, simulation, generation and browser C testing without uploading project contents.
14. [ARN-PROJ-001.14] WHEN exporting canonical project JSON, THE Engine SHALL sort only semantically unordered collections by stable ID, preserve ordered arguments and test timelines, and encode long tick/time counters losslessly.

### Requirement 9: P1 — Block Diagram Editor

**User Story:** As a user, I want to insert blocks, connect typed ports, branch wires, label signals, copy and paste selections, and undo and redo compound edits on the canvas, so that I can build and modify function graphs efficiently.

#### Acceptance Criteria

1. [ARN-EDIT-001] WHEN a user inserts a block from the palette, THE Editor SHALL place it at the pointer position with its default parameter values, typed input and output port handles and a stable block ID.
2. [ARN-EDIT-001.02] WHEN a user connects compatible ports with valid directions and an unoccupied single-writer input, THE Editor SHALL create the wire; invalid connections SHALL leave the document unchanged and display the specific reason.
3. [ARN-EDIT-001.03] WHEN a user connects an output to multiple inputs (fan-out), THE Editor SHALL create a branch wire that correctly represents a single producer driving multiple consumers.
4. [ARN-EDIT-002] WHEN a user attempts to connect ports of incompatible types, THE Editor SHALL prevent the connection and display the type mismatch reason without leaving a dangling wire.
5. [ARN-EDIT-001.05] WHEN a user performs a compound edit (move multiple blocks, reconnect and rename), THE Editor SHALL record the entire compound as one undoable action.
6. [ARN-EDIT-003] WHEN a user undoes or redoes an action, THE Editor SHALL restore the diagram to the previous or next state without changing any entity's stable ID.
7. [ARN-EDIT-001.07] WHEN a user copies and pastes a selection, THE Editor SHALL assign new stable IDs to all pasted blocks and connections and preserve relative positions.
8. [ARN-EDIT-001.08] WHEN a user searches for a block or signal name, THE Editor SHALL navigate to the matching element and select it.
9. [ARN-EDIT-001.09] WHEN a user moves a block without changing any typed port connection, THE C_Generator SHALL produce byte-identical C source on next generation (layout-independence property).

### Requirement 10: P1 — P1 Block Library

**User Story:** As a user, I want access to the P1 block palette — including inports, outports, constants, parameters, integer arithmetic, saturation, cast, Boolean logic, comparisons, Switch, Bitwise AND, Unit Delay and a probe — so that I can build the three P1 example functions without additional blocks.

#### Acceptance Criteria

1. [ARN-BLOCK-001] THE Editor SHALL provide the following P1 blocks in the library palette: Inport, Outport, Constant, Parameter, integer Add, integer Subtract, Saturation, Cast, Boolean AND, Boolean OR, Boolean NOT, Compare (≥, ≤, ≠), Switch, Bitwise AND, Unit Delay and Probe/Scope.
2. [ARN-BLOCK-001.02] WHEN a user instantiates a P1 integer Add or Subtract block, THE Block SHALL document a widened intermediate type, saturate the result at the declared output width and report any overflow count during simulation.
3. [ARN-BLOCK-001.03] WHEN a P1 saturating integer Add block computes `32000 + 2000` as signed 16-bit, THE Block SHALL return `32767`.
4. [ARN-BLOCK-001.04] WHEN a P1 saturating integer Subtract block computes `−32000 − 2000` as signed 16-bit, THE Block SHALL return `−32768`.
5. [ARN-BLOCK-001.05] WHEN a user instantiates a Saturation block with declared lower and upper limits, THE Block SHALL clamp the input to [lower, upper] inclusive and produce the clamped value as a correctly typed output.
6. [ARN-BLOCK-001.06] WHEN a user instantiates a Cast block, THE Engine SHALL require an explicit destination type; P1 integer-to-integer casts SHALL clamp to the destination range before narrowing, Boolean casts SHALL require explicit comparison or Switch blocks, and unsupported conversions SHALL be rejected.
7. [ARN-BLOCK-001.07] WHEN a user instantiates a Unit Delay block, THE Block SHALL require an explicit initial value declaration and return the declared initial value on its first activation and the saved value from its previous activation thereafter.
8. [ARN-BLOCK-001.08] WHEN a Boolean AND block receives two inputs, THE Block SHALL evaluate all four input combinations correctly: `(false,false)→false`, `(false,true)→false`, `(true,false)→false`, `(true,true)→true`.
9. [ARN-BLOCK-001.09] WHEN a Boolean OR block receives two inputs, THE Block SHALL evaluate all four input combinations correctly: `(false,false)→false`, `(false,true)→true`, `(true,false)→true`, `(true,true)→true`.
10. [ARN-BLOCK-001.10] WHEN a Boolean NOT block receives one input, THE Block SHALL return `false` for `true` input and `true` for `false` input.
11. [ARN-BLOCK-001.11] WHERE the generation target does not support a P1 block kind, THE C_Generator SHALL report an unsupported-block diagnostic identifying the block ID and kind before attempting emission.
12. [ARN-BLOCK-001.12] WHEN a block is validated, THE Engine SHALL require its versioned port schema, types, direct-feedthrough matrix, state/init/update definition and numeric contract; production generation SHALL exclude test-only scopes and stimulus blocks.
13. [ARN-BLOCK-001.13] WHEN Saturation limits are reversed or Switch branch types disagree, THE Engine SHALL report a property-level validation error before execution; Compare SHALL use equally typed operands and Bitwise AND SHALL use `u8` bit patterns.

### Requirement 11: P1 — Data Dictionary — P1 Types and Calibrations

**User Story:** As an automotive engineer, I want to define scalar signal types with units, raw/physical scaling, initial values, C symbol mapping and tunable calibrations in the dictionary, so that every downstream artifact — simulator, generated C, harness — uses a single authoritative definition.

#### Acceptance Criteria

1. [ARN-DICT-003] THE Dictionary SHALL support Boolean, `i16` (signed 16-bit) and `u8` (unsigned 8-bit) scalar signal and parameter types with stable IDs, units, scale/bias metadata, initial values, tunability flags and C symbol mappings at the P1 release.
2. [ARN-DICT-003.02] WHEN a user defines a signal with a scale factor, THE Inspector SHALL display both the raw stored value and the computed physical value side by side at every tick during simulation.
3. [ARN-DICT-004] WHEN the user views a dictionary entry for `temp_raw` with scale 0.1 and a live simulation value of 870 raw counts, THE Inspector SHALL display `870 (87.0 °C)`.
4. [ARN-DICT-003.04] WHEN a user defines a calibration with `cut_in = 900` and `cut_out = 850`, THE Dictionary SHALL enforce the constraint `cut_out < cut_in` at entry time and reject any single or batch revision that violates it.
5. [ARN-DICT-001] WHEN a tunable calibration changes, THE Test_Manager SHALL identify all dependent run results, record the new calibration revision in the Run_Fingerprint and preserve any approved expected values without alteration.
6. [ARN-DICT-002] WHEN a user pastes multiple dictionary edits as a batch, THE Dictionary SHALL preview and validate the full proposed revision, then commit the entire batch in one undoable operation or identify every invalid cell and write zero entries.
7. [ARN-DICT-003.07] WHEN a user undoes a dictionary batch commit, THE Dictionary SHALL restore every affected entry to its pre-commit values in one undo action.
8. [ARN-DICT-003.08] WHEN a user submits a batch that requests `cut_in = 800` and `cut_out = 850`, THE Dictionary SHALL reject the entire batch and report the violated constraint without committing any entry.
9. [ARN-DICT-003.09] WHEN a user submits a batch that requests `cut_in = 800` and `cut_out = 750`, THE Dictionary SHALL accept and commit both entries atomically even if updating `cut_in` first would temporarily violate the constraint.
10. [ARN-DICT-003.10] FOR ALL valid calibration sets, applying the same overlay twice SHALL produce the same calibration state as applying it once (idempotence property).
11. [ARN-DICT-003.11] WHEN an effective calibration revision or its activation timeline changes with other run inputs fixed, THE Test_Manager SHALL derive a new Run_Fingerprint; a no-op reapplication SHALL retain the revision, and changes to other run inputs SHALL also invalidate the result.
12. [ARN-DICT-003.12] WHEN physical values are edited, THE Dictionary SHALL use exact declared scale/bias and explicit rounding, preview the raw value and reject values outside the raw type or calibration bounds; signal range metadata SHALL NOT implicitly clamp runtime signals.
13. [ARN-DICT-003.13] WHEN a valid calibration batch is applied during a paused run, THE Engine SHALL publish it atomically before the next unprocessed tick and record that tick and revision in the replay timeline; rejected batches SHALL leave the prior calibration active.

### Requirement 12: P1 — Fixed-Rate Scheduler

**User Story:** As an automotive engineer, I want to assign functions to fixed periodic tasks specified in integer microseconds, inspect the computed schedule, and have the simulator enforce the declared execution order at every tick, so that timing behavior is fully defined before simulation or code generation.

#### Acceptance Criteria

1. [ARN-SCHED-001] THE Scheduler SHALL initialize a new project with one default 10 ms task (period = 10,000 µs, offset = 0 µs) and require `period > 0` and `0 ≤ offset < period` for every task.
2. [ARN-SCHED-001.02] WHEN a P1 project runs, THE Scheduler SHALL accept exactly one periodic task with offset zero, support automatic base equal to its period or a positive manual base dividing that period, and reject multiple tasks or nonzero offsets until P2.
3. [ARN-SCHED-001.03] WHEN simulation runs, THE Scheduler SHALL activate a task only when `time_µs >= offset` and `(time_µs - offset) mod period = 0`; P2 tasks SHALL execute by ascending numeric priority, then stable task ID.
4. [ARN-SCHED-001.04] WHEN a stop time does not fall on a base-tick grid boundary, THE Scheduler SHALL reject the stop time and report the nearest valid lower and upper values.
5. [ARN-TIME-001] WHEN a user changes only the stop time or the display decimation factor, THE Scheduler SHALL preserve the configured base tick and all sample hits in the shared interval, producing identical per-tick outputs for every common tick.
6. [ARN-SCHED-001.06] WHEN a user runs N steps after initialization, THE Scheduler SHALL process ticks `0…N−1` (none for N=0); WHEN running through an on-grid time T, THE Scheduler SHALL process `T / base_tick_µs + 1` base ticks including time zero.
7. [ARN-SCHED-001.07] WHEN validating periods, counters and stop times, THE Engine SHALL reject negative or out-of-range values and arithmetic overflow before execution, preserving integer microsecond and tick precision across JSON/JavaScript.
8. [ARN-SCHED-001.08] WHEN a manual base step is configured, THE Scheduler SHALL require exact divisibility of all periods and offsets, display the resulting schedule and keep display/playback timing independent of execution.

### Requirement 13: P1 — Graph Validation and Cycle Detection

**User Story:** As a user, I want the system to validate my block graph before simulation or generation and report every type mismatch, unsupported construct, algebraic loop and rate crossing as a navigable diagnostic, so that I can find and fix errors without guessing.

#### Acceptance Criteria

1. [ARN-GRAPH-002] WHEN validating a graph, THE Engine SHALL order ready operations deterministically using stable semantic IDs and report each diagnosed same-tick algebraic loop as an ordered path of connected block/port pairs.
2. [ARN-GRAPH-002.02] WHEN a same-tick loop is diagnosed, THE Engine SHALL name every block and port in the cycle in connection order so the user can navigate to any element in the path.
3. [ARN-GRAPH-002.03] WHEN a Unit Delay with an explicit initial value breaks the only same-tick cycle, THE Engine SHALL accept the graph and use that initial value on its first activation, then its previously committed value on later activations.
4. [ARN-GRAPH-002.04] WHEN two or more operations are topologically independent within a task, THE Engine SHALL break ties using the lexicographic order of their stable semantic IDs to produce a deterministic evaluation order.
5. [ARN-GRAPH-002.05] WHEN the same graph is deserialized with node entries in a different serialized order but with identical stable IDs, THE C_Generator SHALL produce byte-identical C source and THE Reference_Interpreter SHALL produce identical traces (serialization-order independence property).
6. [ARN-DIAG-001] IF any construct is unsupported by the selected execution or generation profile, THEN THE Engine SHALL reject that operation with a model location and no partial output; the additional production evidence release policy applies from P3.
7. [ARN-GRAPH-002.07] WHEN a direct cross-task signal edge is detected without a Rate Transition block, THE Engine SHALL report a missing-rate-transition diagnostic identifying both endpoints and the two task identities.
8. [ARN-GRAPH-002.08] WHEN validating any model from the editor, CLI or an imported project, THE Engine SHALL check unique IDs, required ports, single writers, type/unit compatibility, valid symbols, reference integrity and resolved rates before interpretation or generation.

### Requirement 14: P1 — Reference Interpreter (MIL Simulation)

**User Story:** As a user, I want to run my function graph tick by tick in the browser using the reference interpreter, pause at any tick, inspect signal values and reset to tick zero, so that I can verify model behavior interactively without compiling C.

#### Acceptance Criteria

1. [ARN-SIM-001] WHEN running a valid graph, THE Reference_Interpreter SHALL snapshot inputs, calibrations and saved state, evaluate the direct-feedthrough schedule, stage state writes and commit at the boundary, publishing the current tick outputs with their timestamp; P2 cross-task writes SHALL obey the same boundary.
2. [ARN-SIM-001.02] WHEN a user steps one tick, THE Reference_Interpreter SHALL evaluate exactly one tick and pause, leaving all probe values updated.
3. [ARN-SIM-001.03] WHEN a user resets the simulation, THE Reference_Interpreter SHALL reinitialize all state elements to their declared initial values and set the tick counter to zero.
4. [ARN-SIM-001.04] WHEN a user sets a probe on a signal, THE Scope SHALL record each actual sample hit with its value and base-tick index; held display values between hits SHALL NOT create extra assertion samples.
5. [ARN-SIM-002] WHEN a paused simulation receives a valid tunable update, THE Workspace SHALL retain its earlier trace and record an immutable calibration event at the next unprocessed tick under a new run revision so the combined timeline can be replayed.
6. [ARN-SIM-001.06] WHILE a simulation is running, THE Reference_Interpreter SHALL report the current tick index to the UI at a rate that keeps the progress display current without overloading the message channel.
7. [ARN-SIM-001.07] WHEN a user runs `FlagAtBit7` with inputs `[0x00, 0x7F, 0x80, 0xFF]` in MIL, THE Reference_Interpreter SHALL produce outputs `[false, false, true, true]` exactly.

### Requirement 15: P1 — C Generation — Function Interface and P1 Emission

**User Story:** As an automotive engineer, I want to preview the exact C prototype before generation, control the function interface through a dedicated editor and download the complete generation bundle, so that the generated C is ready to integrate without manual editing.

#### Acceptance Criteria

1. [ARN-CGEN-002] WHEN a user opens the function interface editor, THE C_Generator SHALL display the current prototype preview including symbol name, argument names, directions, by-value or by-pointer policy, state struct name and calibration struct name.
2. [ARN-CGEN-002.02] WHEN a user confirms interface settings and triggers generation, THE C_Generator SHALL emit C11 source and header matching the previewed prototype with no discrepancy between the preview and the emitted declarations.
3. [ARN-CGEN-002.03] WHEN Aaron generates `LimitFanDemand`, THE C_Generator SHALL emit a scalar-return function `uint8_t LimitFanDemand(int16_t request_pct)` with no state struct.
4. [ARN-CGEN-002.04] WHEN Aaron generates `FanLatch`, THE C_Generator SHALL emit `void FanLatch_Init(FanLatch_State *state)` and `void FanLatch_Step(FanLatch_State *state, const FanLatch_In *in, const FanLatch_Cal *cal, FanLatch_Out *out)` with caller-owned state.
5. [ARN-CGEN-002.05] WHEN a user downloads the generation bundle, THE C_Generator SHALL include the C source, header, build instructions, interface description, harness, source map and build manifest with digests as a single downloadable archive.
6. [ARN-CGEN-002.06] WHERE a function has no state, THE C_Generator SHALL generate a stateless scalar-return or output-struct ABI with no `_Init` entry point.
7. [ARN-CGEN-002.07] WHEN the model, stable IDs, generator version, target profile, interface and compilation inputs are unchanged, THE C_Generator SHALL reproduce byte-identical source and an identical Build_Fingerprint.
8. [ARN-CGEN-002.08] WHEN a C interface is accepted, THE Engine SHALL validate symbol syntax, reserved names, collisions and supported ownership/constness rules; THE interface description SHALL specify pointer lifetime, non-null and non-overlap preconditions and every write owner.
9. [ARN-CGEN-002.09] WHEN exporting the P1 algorithm, THE C_Generator SHALL avoid heap allocation, mutable global state, recursion, unbounded loops, hardware headers and OS/I/O calls; for `FlagAtBit7`, the declared prototype SHALL be `bool FlagAtBit7(uint8_t value)` using `<stdbool.h>`.
10. [ARN-CGEN-002.10] WHEN a signature changes, THE Harness_Generator SHALL regenerate typed bindings using stable port IDs, retain authored tests and mark removed or incompatible bindings Needs-repair without silently coercing data.

### Requirement 16: P1 — Test Manager Authoring and Verdicts

**User Story:** As a user, I want to author test cases with per-tick expected values, run them against the model and compiled C and see the first diverging tick with signal values and model location, so that I can pinpoint and fix behavioral discrepancies.

#### Acceptance Criteria

1. [ARN-TEST-002] WHEN a test case has no expected value for an assertion, THE Test_Manager SHALL show that assertion as **Unassessed** and exclude it from the behavioral pass count.
2. [ARN-TEST-002.02] WHEN a generated harness has no test cases, THE Test_Manager SHALL show the harness status as **No cases** with zero behavioral verdicts.
3. [ARN-TEST-003] WHEN emitted C bytes change, THE Test_Manager SHALL mark dependent results stale and, on the next requested run, rebuild under the new fingerprint and report model/C divergence against that exact revision.
4. [ARN-TRACE-001] WHEN a comparison fails, THE Test_Manager SHALL display the first failing tick, the signal ID, the expected value, the actual value, the backend identifier (MIL or compiled-C), the source revision and the navigable model or source location when available.
5. [ARN-TEST-004] WHEN a user imports test vectors from a typed CSV or JSON file, THE Test_Manager SHALL parse the file, validate signal names and types against the current function interface, reject the import if any column is incompatible and present the parsed cases for review before committing.
6. [ARN-TEST-002.06] WHEN a suite runs, THE Test_Manager SHALL distinguish Pass, Fail, Unassessed, No-cases, Needs-repair, Compile-failed, Toolchain-unavailable, Timeout, Cancelled, Crash, Resource-limit, Missing-signal, Missing-tick and Stale; failure reports SHALL count actual mismatching samples and report first/last mismatch ticks, not count the intervening span as mismatches.
7. [ARN-TEST-002.07] WHEN a user deliberately changes the expected duty at tick 3 in a FanLatch test copy, THE Test_Manager SHALL report a Fail verdict at exactly tick 3, displaying both the expected and actual `duty_pct` values.
8. [ARN-TEST-002.08] WHEN a user runs the same test case against both MIL and compiled-C backends, THE Test_Manager SHALL display both results side by side with their backend labels and fingerprints.
9. [ARN-TEST-005] WHEN Aaron exports a test bundle, THE Test_Manager SHALL generate a portable CMake/CTest build alongside the C source so that the exported tests can be built and run outside Aaron without the editor.
10. [ARN-TEST-002.10] WHEN approved expected values exist, THE Test_Manager SHALL preserve them across every regeneration including signature changes, marking incompatible bindings Needs-repair until explicitly repaired by the author.
11. [ARN-TEST-002.11] WHEN a case runs against both MIL and generated C with the same stimuli, state and calibration timeline, THE Test_Manager SHALL compare each backend independently against the oracle and separately report model/C agreement; a common wrong output SHALL fail both requirements checks even when back-to-back agreement passes.
12. [ARN-TEST-002.12] WHEN a case supplies a sparse stimulus timeline, THE Test_Manager SHALL require an initial value for each input and use zero-order hold between explicit samples; absent expected values SHALL remain Unassessed and SHALL NOT be filled from actual results.
13. [ARN-TEST-002.13] WHEN a case is authored, THE Test_Manager SHALL persist setup/reset, initial state, typed vectors, constant/step/ramp stimuli, calibration events, expectations and provenance independently of generated harness files; each case SHALL initialize fresh state.
14. [ARN-TEST-002.14] WHEN results are aggregated, THE Test_Manager SHALL distinguish requirements assertions, approved baseline regression, unreviewed candidate baselines, model/C comparisons and smoke checks; partial or empty assertions SHALL NOT count as a complete behavioral pass.
15. [ARN-TEST-002.15] WHEN integer or Boolean outputs are compared, THE Test_Manager SHALL compare exact typed values on aligned ticks and sample hits, and report missing or extra samples separately from unequal values.

### Requirement 17: P1 — Instance Isolation

**User Story:** As an automotive engineer, I want two independently initialized instances of a stateful function to produce the same result as when each runs alone, so that the generated code has no hidden global state.

#### Acceptance Criteria

1. [ARN-STATE-001] WHEN two instances of the same stateful function are called with interleaved step sequences, THE Reference_Interpreter SHALL produce the same per-tick outputs for each instance as when that instance runs in an isolated simulation.
2. [ARN-STATE-001.02] WHEN two FanLatch instances are initialized with different histories and their steps are interleaved, THE Reference_Interpreter SHALL keep their `previous_command` state values independent.
3. [ARN-STATE-001.03] WHEN the generated `FanLatch_Step` is called for two separate caller-owned `FanLatch_State` structs with interleaved calls, THE compiled-C result SHALL match the isolated trace for each instance independently.
4. [ARN-STATE-001.04] FOR ALL interleaved call sequences of two stateful function instances with any valid input streams, the trace of instance A SHALL equal the trace of instance A run alone with the same inputs (isolation invariant property).

### Requirement 18: P1 — Scope Transport

**User Story:** As a user, I want simulation samples delivered to the UI with correct tick alignment, type fidelity and run identity regardless of the chunk size used to transfer them, so that the scope display and test assertions see every sample exactly once.

#### Acceptance Criteria

1. [ARN-SCOPE-002] WHEN scope samples cross the Simulation_Worker boundary, THE Scope SHALL preserve their native types, run identity, sample hits and integer tick alignment across all chunk boundaries.
2. [ARN-SCOPE-002.02] WHEN ticks 0–9,999 of `(tick mod 32) < 16` are recorded with chunk size 16, THE Scope SHALL reconstruct 10,000 samples and 624 total transitions: 312 true-to-false and 312 false-to-true, with no transition counted before tick zero.
3. [ARN-SCOPE-002.03] WHEN the same signal is recorded with chunk size 19, THE Scope SHALL produce the same 10,000 samples and 624 transitions at identical tick indices.
4. [ARN-SCOPE-002.04] THE Scope SHALL deliver samples via transferable `ArrayBuffer` objects and SHALL support a reuse policy to minimize allocation pressure.
5. [ARN-SCOPE-002.05] WHERE shared memory is unavailable, THE Scope SHALL continue using its baseline transferable ArrayBuffer transport without losing samples; optional shared memory SHALL NOT be required for model execution.
6. [ARN-SCOPE-002.06] WHEN Wasm memory grows during simulation, THE Simulation_Worker SHALL reacquire any borrowed Wasm memory views before reading further scope data.
7. [ARN-SCOPE-002.07] THE Workspace SHALL record scope throughput, peak buffered bytes and UI latency on a named reference machine for P1 baseline reporting.
8. [ARN-SCOPE-002.08] WHEN recording a fixed set of probes, THE Scope SHALL deliver exactly one sample per declared sample hit per signal, with no duplicates or gaps; `tick_count × probe_count` applies only when every probe hits on every base tick.
9. [ARN-SCOPE-002.09] WHEN the bounded scope queue fills, THE Simulation_Worker SHALL apply backpressure or stop with Resource-limit; display decimation SHALL NOT drop samples required by assertions, and every chunk SHALL carry run revision, signal/type, sequence and tick/sample-hit metadata.

### Requirement 19: P1 — Workspace Layout, Keyboard Accessibility and Persistence

**User Story:** As a user, I want a standard workbench layout with a docked block library on the left, tabbed diagrams and C preview in the center, an inspector on the right, and scopes and diagnostics below, with my arrangement persisted per session, fully keyboard-navigable and screen-reader accessible.

#### Acceptance Criteria

1. [ARN-WORK-001] THE Workspace SHALL provide a left dock hosting the block library and project explorer, a center area hosting tabbed diagram and C preview documents, a right dock hosting the Inspector and Dictionary, and a bottom dock hosting the Scope, Test_Manager and diagnostics.
2. [ARN-WORK-001.02] WHEN a user resizes a dock panel, THE Workspace SHALL record the new dimension and restore it on the next session.
3. [ARN-WORK-001.03] WHEN a user closes and reopens the browser, THE Workspace SHALL restore all panel dimensions, tab identities and document positions from the persisted layout.
4. [ARN-WORK-002] THE Workspace SHALL support keyboard-only block insertion (open palette with keyboard shortcut, navigate with arrow keys, confirm with Enter), port connection (Tab to cycle handles, Enter to initiate and confirm) and panel navigation (keyboard shortcut to focus each named panel).
5. [ARN-WORK-001.05] THE Workspace SHALL provide screen-reader labels for every block, wire, port, panel and toolbar control using ARIA roles appropriate to their function.
6. [ARN-WORK-001.06] THE Workspace SHALL communicate type and rate information through text labels and symbols in addition to any color coding so that the diagram is usable without color distinction.
7. [ARN-WORK-001.07] WHERE the available viewport is below a defined breakpoint, THE Workspace SHALL switch to a compact single-panel layout and preserve diagram editing capability.

### Requirement 20: P1 — Headless Replay and CLI

**User Story:** As a developer, I want to run simulation, generation and tests from the command line using the same project file, so that CI can verify model behavior without a browser.

#### Acceptance Criteria

1. [ARN-HEAD-001] WHEN a user runs `aaron validate <project>`, THE CLI SHALL load the project, run the Engine validator, report all diagnostics with navigable IDs and exit with a nonzero code if any error is present.
2. [ARN-HEAD-001.02] WHEN a user runs `aaron simulate <project> --stop-time <T>`, THE CLI SHALL execute the Reference_Interpreter for the specified duration and write a machine-readable JSON trace to the output path.
3. [ARN-HEAD-001.03] WHEN a user runs `aaron generate <project> --function <name>`, THE CLI SHALL invoke C_Generator and write the generation bundle (source, header, harness, manifest) to the output directory.
4. [ARN-HEAD-001.04] WHEN a user runs `aaron test --backend native <project>`, THE CLI SHALL compile the generated C with the host toolchain, execute all test cases and write JUnit XML and machine-readable JSON results.
5. [ARN-HEAD-001.05] WHEN the CLI produces test results, THE CLI SHALL report the same pass/fail verdicts as the browser Test_Manager for the same project, vectors and calibration revision.
6. [ARN-HEAD-001.06] WHEN the project and pinned build configuration are unchanged, THE CLI SHALL reproduce source bytes, fingerprints and canonical verdict content; reports MAY differ in explicitly separated timestamps, durations, host paths and environment measurements.
7. [ARN-HEAD-001.07] WHEN `aaron report <results>` runs, THE CLI SHALL render the saved JSON results into an inspectable human report without rerunning tests or changing their provenance.
8. [ARN-HEAD-001.08] WHEN commands finish, THE CLI SHALL return exit 0 only for successful requested operations (all assessed cases passing for tests), exit 1 for assertion failures and exit 2 for invalid/incomplete execution including no cases, missing or unassessed required assertions and unavailable tools.

### Requirement 21: P1 — Worked Example Functions

**User Story:** As a user and automotive engineer, I want the three P1 example functions — `LimitFanDemand`, `FlagAtBit7` and `FanLatch` — to build correctly with the P1 toolchain and produce the hand-derived outputs from the spec brief section 12, so that the P1 milestone has an independent behavioral oracle.

#### Acceptance Criteria

1. [ARN-FIX-001] WHEN a user builds and runs `LimitFanDemand` with inputs `[−5, 0, 42, 100, 130]` in both MIL and compiled-C, Aaron SHALL produce outputs `[0, 0, 42, 100, 100]` for each backend independently.
2. [ARN-FIX-002] WHEN a user builds and runs `FlagAtBit7` with inputs `[0x00, 0x7F, 0x80, 0xFF]` in both MIL and compiled-C, Aaron SHALL produce outputs `[false, false, true, true]` for each backend independently.
3. [ARN-FIX-003] WHEN a user builds and runs `FanLatch` for 7 ticks in both MIL and compiled-C with the fixture inputs and calibrations `cut_in=900, cut_out=850`, Aaron SHALL produce duty outputs `[0, 100, 100, 0, 100, 100, 0]` at ticks 0–6 for each backend.
4. [ARN-FIX-001.04] WHEN a user runs the FanLatch 7-tick trace, THE Test_Manager SHALL show all seven ticks passing for both MIL and compiled-C when the expected values match the fixture.
5. [ARN-FIX-001.05] WHEN a user changes the expected duty at tick 3 to 100 in a test copy, THE Test_Manager SHALL report a Fail verdict at tick 3 for both MIL and compiled-C independently.
6. [ARN-FIX-001.06] WHEN two FanLatch instances are run interleaved — one using the 7-tick fixture inputs and one using a different history — THE Reference_Interpreter SHALL report the same per-instance outputs as when each runs alone.
7. [ARN-FIX-001.07] WHEN FanLatch is reset and next receives a valid sample strictly within the hysteresis band, both MIL and compiled-C SHALL start with `previous_command=false` and output 0%; an invalid sample SHALL still request 100%.
8. [ARN-FIX-001.08] WHEN a user submits an atomic calibration update that would set `cut_in = 850` and `cut_out = 900`, THE Dictionary SHALL reject the entire update and retain `cut_in=900, cut_out=850`.
9. [ARN-FIX-001.09] WHEN a user changes the `FanLatch` function signature, THE Test_Manager SHALL retain all authored expected values and mark any incompatible harness bindings as requiring repair.
10. [ARN-FIX-001.10] FOR ALL input sequences satisfying the hysteresis rule, MIL and compiled-C SHALL agree on `duty_pct` at every tick (hysteresis agreement property).
11. [ARN-FIX-001.11] WHEN `FanLatch` receives an invalid sample (`valid = false`), THE Reference_Interpreter SHALL treat the temperature as requesting on and output 100% duty regardless of the raw temperature value.

### Requirement 22: P2 — Goto/From Signal Tags

**User Story:** As a user, I want to route a signal to multiple consumers using named Goto/From tags without explicit wire connections, so that large diagrams remain readable without long crossing wires.

#### Acceptance Criteria

1. [ARN-ROUTE-002] WHEN a subsystem uses local `Goto/From` tags, THE Engine SHALL resolve each From reader to exactly one typed Goto producer and THE Editor SHALL support navigation in both directions between paired tags.
2. [ARN-ROUTE-002.02] WHEN a Goto/From pair is resolved, THE Engine SHALL apply the same rate, type and direct-feedthrough cycle checks as for an explicit wire between the same ports.
3. [ARN-ROUTE-002.03] WHEN a From tag has no local Goto producer, THE Engine SHALL report an unresolved-tag error; a Goto with no readers SHALL produce at most an unused-producer warning.
4. [ARN-ROUTE-002.04] WHEN two or more Goto tags share the same name within the same scope, THE Engine SHALL report a duplicate-producer diagnostic.
5. [ARN-ROUTE-002.05] WHEN a From tag creates an implicit rate crossing without a Rate Transition, THE Engine SHALL report the same missing-rate-transition diagnostic as for an explicit cross-rate wire.
6. [ARN-ROUTE-002.06] WHEN local tags are replaced with equivalent explicit wiring, THE Engine SHALL preserve sampled behavior, types and rates; trace comments/source maps MAY differ because routing element IDs differ.

### Requirement 23: P2 — DotProduct Block

**User Story:** As an automotive engineer, I want a DotProduct block that validates vector shape and applies the declared product width, accumulation order and final conversion, so that fixed-length vector operations are type-safe and numerically reproducible.

#### Acceptance Criteria

1. [ARN-MATH-002] WHEN a `DotProduct` block operates on fixed-length vectors, THE Engine SHALL validate that both input vectors have the same length and THE C_Generator SHALL apply the declared product width, accumulation order and final conversion as specified.
2. [ARN-MATH-002.02] WHEN `DotProduct` receives signed 16-bit inputs `[300, 300]` and `[300, −300]` with a wide signed intermediate and a final signed 16-bit output, both MIL and compiled-C SHALL return `0`.
3. [ARN-MATH-002.03] WHEN `DotProduct` input vectors have unequal lengths, THE Engine SHALL report a shape-mismatch diagnostic at validation time.
4. [ARN-MATH-002.04] FOR ALL pairs of valid fixed-length integer vectors within the declared product width, the `DotProduct` result in MIL SHALL equal the compiled-C result (accumulation agreement property).

### Requirement 24: P2 — Full Block Library

**User Story:** As a user, I want access to the full arithmetic, Boolean, bit-manipulation, routing, memory, control and functional block palette, so that I can model a complete embedded controls algorithm without external code.

#### Acceptance Criteria

1. [ARN-BLOCK-002] THE Editor SHALL provide the P2 palette allocated in the design roadmap from brief section 6; explicitly later, optional and target-gated constructs SHALL remain in their named follow-on specs until their acceptance gates pass.
2. [ARN-BLOCK-002.02] WHEN a lookup table is validated, THE Engine SHALL check axis/table shapes, strictly increasing breakpoints and explicit interpolation/extrapolation policy; its conformance suite SHALL cover equality, midpoints, endpoints, outside-range values and quantization.
3. [ARN-BLOCK-002.03] WHEN a user instantiates a forward-Euler discrete integrator with `Ts = 0.01 s` and `x[0] = 0`, THE Block SHALL return outputs `0, 0.01, 0.02` for three ticks of unit input.
4. [ARN-BLOCK-002.04] WHERE a block kind is not supported on the current generation target, THE C_Generator SHALL report an unsupported-block diagnostic identifying the block ID and kind before attempting emission.

### Requirement 25: P2 — Aaron Charts — Core Profile

**User Story:** As a user, I want to model decision logic using sampled state machines with Aaron Charts, with identical behavior for the visual chart, transition table and generated C, so that state-machine behavior is unambiguous and verifiable.

#### Acceptance Criteria

1. [ARN-CHART-001] WHEN a user creates an Aaron Chart, THE Engine SHALL parse the chart's typed expression and action language, resolve scope and types and report any error with a source span and location.
2. [ARN-CHART-001.02] WHEN a chart initializes, THE Engine SHALL enter the declared initial state and execute its entry action exactly once before tick zero.
3. [ARN-CHART-001.03] WHEN a chart activates with a pending `fault` transition at higher priority than `after(3)` on the same tick, THE Engine SHALL execute the `fault` transition and suppress the `after(3)` transition for that activation.
4. [ARN-CHART-002] WHEN two charts use `after(3)` from the same initial state, THE Engine SHALL count each chart's activations independently so that resetting one chart does not affect the other's timer.
5. [ARN-CHART-001.05] WHEN chart and transition-table views edit the same canonical chart AST with the same stable IDs and order, THE C_Generator SHALL emit identical C; independently created equivalent charts SHALL be compared behaviorally.
6. [ARN-CHART-001.06] WHEN a core chart activates, THE Engine SHALL evaluate guards against the pre-action snapshot in visible unique priority order, take at most one external transition, perform exit/transition/entry actions in order and run during actions only if no transition occurs.
7. [ARN-CHART-001.07] WHEN a chart enters a state at its own activation j, THE Engine SHALL first enable `after(N)` at activation j+N for positive integer N; initialization counts as entry at activation zero and reset SHALL clear timers and suppress other transitions on that activation.
8. [ARN-CHART-001.08] WHEN a chart or decision table is validated, THE Engine SHALL reject missing initialization, duplicate priorities, ambiguous defaults, junction cycles and uninitialized observable data; ordered first-match decision tables SHALL have an explicit default and diagnose provable shadowed/uncovered rows.
9. [ARN-CHART-001.09] WHEN a chart or table is serialized, THE Engine SHALL use a typed data-only AST without JavaScript evaluation or arbitrary C snippets, and retain source spans for navigable errors.

### Requirement 26: P2 — Multi-Rate Scheduling and Rate Transitions

**User Story:** As an automotive engineer, I want to define multiple fixed-period tasks with phase offsets, have cross-rate signals mediated by explicit Rate Transitions with declared initial values and understand exactly when a consumer sees each producer value, so that all inter-task timing is explicit and verifiable.

#### Acceptance Criteria

1. [ARN-SCHED-003] WHEN a project has tasks at 10 ms and 50 ms, THE Scheduler SHALL activate the 50 ms task at ticks 0, 5, 10, … (for a 10 ms base tick) and the 10 ms task at every tick.
2. [ARN-SCHED-003.02] WHEN a 10 ms producer emits 1, 2, 3, … and a Rate Transition is initialized to 0 with the strictly-prior policy, THE Scheduler SHALL deliver `[0, 5, 10]` to the 50 ms consumer at 0, 50 and 100 ms.
3. [ARN-SCHED-003.03] WHEN a Rate Transition between tasks is missing, THE Engine SHALL diagnose a direct cross-task edge and report it as a validation error.
4. [ARN-SCHED-003.04] WHEN a Rate Transition is present at a coincident release (both producer and consumer activate at the same tick), THE Scheduler SHALL deliberately introduce latency by using the last value committed strictly before the consumer tick and THE Inspector SHALL display the producer's sample tick.
5. [ARN-SCHED-003.05] WHEN periods are 10 ms/offset 0 and 25 ms/offset 5 ms, THE Scheduler SHALL compute an automatic base of 5 ms and release the second task at 5, 30 and 55 ms.
6. [ARN-SCHED-003.06] WHEN a 50 ms producer publishes 1 at time zero through a transition initially 0, THE 10 ms consumer SHALL first observe 1 at 10 ms and SHALL observe 0 at time zero.
7. [ARN-SCHED-003.07] WHEN a schedule hyperperiod exceeds the design budget, THE Scheduler SHALL use bounded integer release counters instead of allocating an unbounded schedule table; generated periodic execution SHALL remain allocation-free.

### Requirement 27: P2 — Extended Data Dictionary

**User Story:** As an automotive engineer, I want the full dictionary feature set including fixed-point types, buses, enums, tables and configuration sets, so that every signal and calibration in a production function has a complete, auditable definition.

#### Acceptance Criteria

1. [ARN-DICT-005] WHEN a user defines a fixed-point type with a declared fractional length, THE Dictionary SHALL store raw and physical representations, validate product/accumulator widths and report any rounding or overflow boundary violation during simulation.
2. [ARN-DICT-005.02] WHEN a user defines an enum type, THE Dictionary SHALL require unique encoding values for every member and enforce typed comparison in expressions.
3. [ARN-DICT-005.03] WHEN a user creates a configuration set, THE Dictionary SHALL record the versioned task schedule, solver policy, numeric profile, target ABI and optimization switches as a named, selectable preset.
4. [ARN-DICT-005.04] WHEN extended types are released, THE Dictionary SHALL support the roadmap integer widths, target-gated floats/64-bit types, aliases, fixed-shape arrays/matrices and ordered nested buses with explicit ABI metadata and conversion rules.
5. [ARN-DICT-005.05] WHEN shared dictionaries or reusable libraries are referenced, THE Engine SHALL resolve pinned revisions, diagnose cycles/name collisions and expose where-used and rename impact; configuration and calibration overlays SHALL preserve immutable defaults.
6. [ARN-DICT-005.06] WHEN fixed-point math runs, THE Engine SHALL implement the versioned widening, rescaling, rounding and saturation rules; signed 16-bit raw 384 × raw 128 with 8 fractional bits SHALL yield raw 192, with separate tests for ties-to-even and toward-zero.
7. [ARN-DICT-005.07] WHEN floating-point generation is selected, THE Engine SHALL require an explicit target representation, NaN/Inf/denormal/contraction policy and strict compiler flags; THE Test_Manager SHALL use declared per-signal tolerances and handle nonfinite values explicitly.

### Requirement 28: P3 — C Generation Optimization Profiles

**User Story:** As a user, I want to select Readable, Size and Speed C generation profiles and compare their outputs against an independent reference, so that I can trade off code clarity against performance for my target.

#### Acceptance Criteria

1. [ARN-CGEN-003] WHEN a user selects the Readable profile, THE C_Generator SHALL emit explicit temporaries, preserve all function boundaries and retain all trace points without inlining.
2. [ARN-CGEN-003.02] WHEN a user selects the Size profile, THE C_Generator SHALL apply constant folding for immutable values, dead pure code removal and safe helper sharing, and SHALL report linked text, read-only data and RAM size relative to the Readable profile on the same toolchain.
3. [ARN-CGEN-003.03] WHEN a user selects Speed, THE C_Generator SHALL preserve numeric, ABI and observability contracts while applying verified specialization/inlining; reports SHALL identify code-size cost and measured target cycles, or mark target timing Unmeasured without substituting browser elapsed time.
4. [ARN-CGEN-003.04] FOR ALL optimization profiles applied to the same function with the same inputs, MIL and compiled-C SHALL agree on all outputs (optimizer equivalence property).
5. [ARN-CGEN-003.05] WHEN optimizing, THE C_Generator SHALL preserve tunables, state/fault side effects, sample hits, rounding boundaries and requested measurements, report eliminated elements and pass independent and reference-equivalence vectors for each pass and supported pass combination.

### Requirement 29: P3 — Structural Coverage Measurement

**User Story:** As an automotive engineer, I want to measure structural coverage at the model level and the instrumented C level, with results mapped to model elements, source spans and contributing tests, so that I can demonstrate independent coverage for safety-relevant decisions.

#### Acceptance Criteria

1. [ARN-COV-002] WHEN an engineer selects a coverage result, THE Test_Manager SHALL map the measured metric, contributing test cases, source span and Build_Fingerprint to the corresponding model objects.
2. [ARN-COV-002.02] WHEN a user runs `(false,true)` and `(true,true)` for Boolean `A && B`, THE Test_Manager SHALL report decision coverage for both outcomes and demonstrate A's independent effect for MC/DC.
3. [ARN-COV-002.03] WHEN a user opens a different build, THE Test_Manager SHALL mark the earlier coverage overlay as **historical** and require re-measurement against the new build.
4. [ARN-COV-002.04] WHEN a coverage overlay is generated for a build, THE Test_Manager SHALL record the coverage tool identity, version and configuration alongside the metric.
5. [ARN-COV-002.05] WHEN MC/DC is claimed for `A && B`, THE Test_Manager SHALL include `(true,false)` with `(true,true)` to demonstrate B in addition to A, identify instrumentation support and distinguish model coverage from measured C coverage, denominators, exclusions and unmeasured or optimized-away elements.

### Requirement 30: P3 — MISRA C Generation Profile

**User Story:** As an automotive engineer, I want a generation profile targeting MISRA C:2025 with build-specific assessment, recorded enforcement, deviations and analyzer integration, so that the generated C can be used as evidence in a production software-development process.

#### Acceptance Criteria

1. [ARN-MISRA-001] WHEN a user selects the MISRA C:2025 generation profile, THE C_Generator SHALL apply the pinned language dialect, emit modeling and emission checks for all supported constructs and record the selected guidelines and applicability in the evidence bundle.
2. [ARN-MISRA-001.02] WHEN an external MISRA-capable analyzer produces a report for the generated source, THE Test_Manager SHALL import the report via its documented result adapter and map each finding to the generated file, line and model revision.
3. [ARN-MISRA-001.03] IF a selected production release policy has unresolved mandatory checks or lacks an edition-permitted approved deviation for an applicable finding, THEN Aaron SHALL block production release, identify the missing evidence and continue allowing learner generation without a compliance claim.
4. [ARN-MISRA-001.04] WHEN exporting production evidence, Aaron SHALL record guideline edition/applicability, enforcement and recategorization plans where applicable, analyzer coverage, manual reviews, deviations, adopted code and a build-specific compliance summary; changed inputs SHALL invalidate the assessment.
5. [ARN-MISRA-001.05] WHEN displaying assessment status, Aaron SHALL distinguish Unassessed, Incomplete, Findings-open and Reviewed-for-this-build/profile, protect licensed rule text from unauthorized redistribution and make no automatic qualification or certification claim.

### Requirement 31: P3 — Requirements Traceability

**User Story:** As an automotive engineer, I want bidirectional links from requirement IDs to model objects, generated C functions and test cases, with derived implementation and verification status, so that I can demonstrate that every requirement is implemented and tested.

#### Acceptance Criteria

1. [ARN-TRACE-002] WHEN a user assigns a requirement ID to a model object, THE Workspace SHALL record the link with the model element ID, revision and verification method.
2. [ARN-TRACE-002.02] WHEN a semantic change affects a linked model object, THE Workspace SHALL mark the impacted requirement links as requiring review.
3. [ARN-TRACE-002.03] WHEN a user generates a traceability report, THE Workspace SHALL list every requirement ID with its linked model objects, C functions, test cases, verification status and open review flags.

### Requirement 32: P4 — AUTOSAR Classic SWC Export

**User Story:** As an automotive engineer, I want to export an Aaron function as a Classic AUTOSAR SWC with ARXML, an RTE adapter and a runnable mapping, so that it can be imported into a standard integration tool and built against the RTE contract.

#### Acceptance Criteria

1. [ARN-AUTO-001] WHEN exporting a Classic AUTOSAR SWC, THE C_Generator SHALL produce release-pinned ARXML, adapter C and headers, RTE stubs, runnable/task mappings and a trace report, keeping `Rte_*` calls in wrappers.
2. [ARN-AUTO-001.02] WHEN the ARXML is imported into a named independent integration tool for a pinned AUTOSAR release, the import SHALL succeed without schema violations.
3. [ARN-AUTO-001.03] WHEN mapping separately scheduled runnables, THE exporter SHALL require synchronized buffering or a verified integration ordering contract preserving strictly-prior cross-rate semantics; unsupported mappings SHALL fail export, and release ownership SHALL prevent double-dispatch by Aaron and the RTE.
4. [ARN-AUTO-001.04] WHEN validating an SWC export, Aaron SHALL verify type/port/memory mappings, schema and references, build/link against the named RTE contract and replay agreed vectors, identifying host, emulator and physical-target evidence separately.

### Requirement 33: P4 — A2L and Measurement Export

**User Story:** As an automotive engineer, I want to export measurement and calibration metadata as A2L for use with XCP-compatible calibration tools, so that a separately supplied XCP stack and calibration tool can use verified address and conversion metadata; A2L export alone does not provide an XCP runtime.

#### Acceptance Criteria

1. [ARN-A2L-001] WHEN a user exports A2L for a generated function, THE C_Generator SHALL map dictionary measurement and calibration IDs to A2L objects with correct conversion methods, units and data types resolved against the linked image symbols.
2. [ARN-A2L-001.02] WHEN the linked image, symbol map, target ABI or dictionary mapping changes, THE exporter SHALL invalidate A2L evidence and require matching-image re-export; missing, ambiguous or out-of-range symbols SHALL fail export.

### Requirement 34: P3 — Imported C Tests and Bounded Analysis

**User Story:** As an engineer, I want to test existing C and replay analysis counterexamples, so that verification does not require every unit to have an Aaron model.

#### Acceptance Criteria

1. [ARN-VERIFY-001] WHEN an imported C unit is selected, THE Test_Manager SHALL validate its typed prototype, headers, dependency effects, state ownership and host/target build contract, generate a driver with declared mocks and run independent expectations without requiring MIL.
2. [ARN-VERIFY-001.02] WHEN a mock is configured, THE Test_Manager SHALL assert call counts/arguments and inject typed return sequences, reporting missing or unexpected calls independently of output mismatches.
3. [ARN-VERIFY-001.03] WHEN bounded analysis runs, THE Engine SHALL record bounds, assumptions, tool identity and outcomes including counterexample, no counterexample within bounds, timeout and inconclusive; it SHALL NOT label a bounded result as an unrestricted proof.
4. [ARN-VERIFY-001.04] WHEN a counterexample is exported, THE Test_Manager SHALL retain its provenance and replay it as typed vectors against the applicable MIL/C backend.
5. [ARN-VERIFY-001.05] WHEN advanced test generation is used, THE Test_Manager SHALL record seeds, parameter partitions, fault/temporal assertions and golden-file provenance so that cases replay identically; debugger snapshots SHALL include state, tick and calibration timeline.

### Requirement 35: P3 — Baselines, Variants and Evidence

**User Story:** As an engineer, I want immutable release baselines and reviewable configuration changes, so that evidence applies to a specific reproducible build.

#### Acceptance Criteria

1. [ARN-BASE-001] WHEN a release baseline is created, Aaron SHALL pin semantic models, dictionaries, libraries, variants, toolchain configuration, test oracles and evidence by revision/digest and retain review history without changing prior baselines.
2. [ARN-BASE-001.02] WHEN variants or configurations are compared, Aaron SHALL show semantic differences, affected callers/tests/artifacts and stale evidence, excluding layout-only differences from executable impact.
3. [ARN-BASE-001.03] WHEN evidence is exported, Aaron SHALL include build/run identities, validation-suite version, supported features, known limitations, reviewer decisions and outstanding checks; missing evidence SHALL remain explicit.
4. [ARN-BASE-001.04] WHEN ReqIF exchange is enabled, Aaron SHALL validate against the selected version and round-trip stable requirement IDs, revisions and links using an independently checked fixture.

### Requirement 36: P3 — Extended Charts

**User Story:** As an engineer, I want hierarchical and event-driven chart constructs with bounded execution, so that complex state logic preserves the core chart timing contract.

#### Acceptance Criteria

1. [ARN-CHART-003] WHEN an extended chart profile is enabled, THE Engine SHALL define ancestor/descendant priority, least-common-ancestor exit/entry, ordered parallel regions, shallow/deep history, internal/external transitions and entry/exit points in versioned executable sequencing fixtures before allowing generation.
2. [ARN-CHART-003.02] WHEN typed events are queued, THE Engine SHALL enforce declared queue and microstep bounds, deterministic consumption/write visibility and an explicit overflow outcome, and reject conflicting shared writes without a resolution policy.
3. [ARN-CHART-003.03] WHEN any extended construct executes, MIL and generated C SHALL agree on outputs, action order, state, timers and diagnostics for priority, reset, history and queue-boundary fixtures.

### Requirement 37: P4 — Target and Exchange Adapters

**User Story:** As an engineer, I want versioned target and plant/test-data adapters, so that external execution preserves the portable algorithm and its test provenance.

#### Acceptance Criteria

1. [ARN-ADAPT-001] WHEN a target runner executes a case, Aaron SHALL record target/transport identity, binary digest, compiler configuration, calibration and observed results, separating host, emulator and physical-hardware measurements.
2. [ARN-ADAPT-001.02] WHEN optional FMI plant coupling is enabled, THE adapter SHALL pin the FMI version/interface and supported binary targets, exchange samples at declared fixed communication points and reject unsupported timing or interpolation requirements.
3. [ARN-ADAPT-001.03] WHEN optional XCP or MDF exchange is enabled, THE adapter SHALL use independently validated protocol/file fixtures, preserve measurement IDs, conversions and timestamps and require matching linked-image metadata where addresses are used.

---

## Acceptance Register

The table below maps every requirement ID to its milestone, the requirement section in this document and an acceptance criterion summary. The 16 named IDs in brief section 13 are preserved. Other base IDs extend coverage; each row also covers the dotted supporting criteria in that section. Design and tasks map these groups to implementation and verification; follow-on detail remains gated by its feature spec.

| Requirement ID | Milestone | Requirement | Acceptance criterion summary |
|----------------|-----------|-------------|------------------------------|
| ARN-WASM-001 | P0 | Req 1 | Engine builds natively and as Wasm; deterministic source and semantic results agree |
| ARN-WASM-002 | P0 | Req 2 | Simulation/generation jobs run in dedicated Web Workers |
| ARN-TOOL-001 | P0 | Req 3 | Browser Clang/LLD toolchain loads; records download size, compile times and cache behavior |
| ARN-TOOL-002 | P0 | Req 3 | Native Clang/GCC provides an independent check for the same generated source |
| ARN-UI-001 | P0 | Req 4 | react-dock, React Flow and Mantine render together without layout failure on resize, focus or reload |
| ARN-CGEN-001 | P0/P1 | Req 5 | C generation publishes source/header/harness/digest atomically |
| ARN-EMIT-002 | P0/P1 | Req 6 | C emitter preserves grouping, typed conversions, symbol identity and trace IDs |
| ARN-TEST-001 | P0/P1 | Req 7 | Compiled-C execution identifies compiler, target and fingerprint |
| ARN-PROJ-001 | P1 | Req 8 | New project initializes with manifest, model, dictionary and default 10 ms task |
| ARN-PROJ-002 | P1 | Req 8 | Autosave to IndexedDB after each semantic change with save/recovery status |
| ARN-PROJ-003 | P1 | Req 8 | Schema migration backs up original and reports failure without overwriting backup |
| ARN-EDIT-001 | P1 | Req 9 | Block insertion assigns stable ID and typed port handles |
| ARN-EDIT-002 | P1 | Req 9 | Incompatible port connections are prevented with type mismatch reason |
| ARN-EDIT-003 | P1 | Req 9 | Undo/redo preserves stable entity IDs |
| ARN-BLOCK-001 | P1 | Req 10 | P1 palette complete including Unit Delay, Cast, Bitwise AND and Probe |
| ARN-DICT-001 | P1 | Req 11 | Tunable change identifies dependent runs and records new calibration revision |
| ARN-DICT-002 | P1 | Req 11 | Dictionary batch paste commits atomically or rejects entirely with zero entries written |
| ARN-DICT-003 | P1 | Req 11 | Boolean, i16 and u8 scalar types with stable IDs, units, scale/bias and C mappings |
| ARN-DICT-004 | P1 | Req 11 | Inspector displays raw and physical values side by side during simulation |
| ARN-SCHED-001 | P1 | Req 12 | Default 10 ms task; period/offset constraints enforced |
| ARN-TIME-001 | P1 | Req 12 | Stop time or decimation change preserves base tick and all sample hits |
| ARN-GRAPH-002 | P1 | Req 13 | Deterministic operation ordering; algebraic loops reported as ordered port paths |
| ARN-DIAG-001 | P1 validation / P3 release | Req 13 | Unsupported construct blocks execution/generation with a navigable location; P3 adds release evidence gates |
| ARN-SIM-001 | P1 | Req 14 | Reference_Interpreter evaluates blocks in topological order per tick |
| ARN-SIM-002 | P1 | Req 14 | Tunable calibration can be changed during paused simulation without discarding trace |
| ARN-CGEN-002 | P1 | Req 15 | Function interface editor previews prototype before generation |
| ARN-TEST-002 | P1 | Req 16 | Missing expected value shown as Unassessed, excluded from pass count |
| ARN-TEST-003 | P1 | Req 16 | C source change stales results; next run rebuilds with divergence reported |
| ARN-TEST-004 | P1 | Req 16 | CSV/JSON test vector import validates signal names and types before committing |
| ARN-TEST-005 | P1 | Req 16 | Exported bundle includes portable CMake/CTest path for standalone use |
| ARN-TRACE-001 | P1 | Req 16 | Comparison failure shows first tick, signal, expected, actual, backend and location |
| ARN-STATE-001 | P1 | Req 17 | Interleaved instance calls produce same trace as isolated runs |
| ARN-SCOPE-002 | P1 | Req 18 | Scope samples preserve types, run identity and tick alignment across all chunk boundaries |
| ARN-WORK-001 | P1 | Req 19 | Standard four-panel layout: left library, center diagrams, right inspector, bottom scope |
| ARN-WORK-002 | P1 | Req 19 | Keyboard-only block insertion, port connection and panel navigation supported |
| ARN-HEAD-001 | P1 | Req 20 | CLI validate/simulate/generate/test commands use same project format and produce same verdicts |
| ARN-FIX-001 | P1 | Req 21 | LimitFanDemand produces [0,0,42,100,100] for inputs [−5,0,42,100,130] in MIL and compiled-C |
| ARN-FIX-002 | P1 | Req 21 | FlagAtBit7 produces [false,false,true,true] for inputs [0x00,0x7F,0x80,0xFF] in MIL and compiled-C |
| ARN-FIX-003 | P1 | Req 21 | FanLatch produces [0,100,100,0,100,100,0] for 7-tick fixture in MIL and compiled-C |
| ARN-ROUTE-002 | P2 | Req 22 | Goto/From tags resolve to single typed producer; ordinary rate/type checks apply |
| ARN-MATH-002 | P2 | Req 23 | DotProduct validates shape and accumulates with declared widths |
| ARN-BLOCK-002 | P2 | Req 24 | Full P2 block palette including controls, tables and test-only blocks |
| ARN-CHART-001 | P2 | Req 25 | Aaron Chart expression language parsed with scope, type checks and source spans |
| ARN-CHART-002 | P2 | Req 25 | Chart activation timers count independently per chart instance |
| ARN-SCHED-003 | P2 | Req 26 | Multi-rate task activations at correct ticks; strictly-prior Rate Transition policy |
| ARN-DICT-005 | P2 | Req 27 | Fixed-point types, enums, buses and configuration sets supported in dictionary |
| ARN-CGEN-003 | P3 | Req 28 | Readable/Size/Speed profiles with measured size and cycle costs |
| ARN-COV-002 | P3 | Req 29 | Coverage metric mapped to model objects, source spans and contributing tests |
| ARN-MISRA-001 | P3 | Req 30 | MISRA C:2025 profile with recorded enforcement and analyzer integration |
| ARN-TRACE-002 | P3 | Req 31 | Bidirectional requirement links to model objects and tests with derived status |
| ARN-AUTO-001 | P4 | Req 32 | AUTOSAR Classic SWC export with ARXML, RTE adapter and runnable mapping |
| ARN-A2L-001 | P4 | Req 33 | A2L export with dictionary measurement/calibration mapped to linked image symbols |
| ARN-VERIFY-001 | P3 | Req 34 | Imported C/mock tests, advanced test cases and bounded-analysis counterexample replay |
| ARN-BASE-001 | P3 | Req 35 | Immutable baselines, variant impact, evidence and versioned ReqIF exchange |
| ARN-CHART-003 | P3 | Req 36 | Extended chart sequencing, bounded events and shared-write rules |
| ARN-ADAPT-001 | P4 | Req 37 | Target runner, optional FMI/XCP/MDF adapters with independent fixtures |
