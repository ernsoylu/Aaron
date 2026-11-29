---
inclusion: always
---

# Engineering rules

- Treat `.kiro/specs/aaron-function-workbench/requirements.md`, `design.md`, and `tasks.md` as the acceptance contract. Preserve requirement IDs and update traceability when behavior changes.
- The repository currently contains specifications, not an implemented app. Do not claim implementation, test execution, or milestone completion without recorded evidence.
- Keep Rust as the semantic authority shared by native CLI and browser Wasm. Keep project interchange versioned and validate it at every input boundary.
- Preserve deterministic execution and generation: stable IDs/order, explicit numeric and timing semantics, canonical inputs, and independent expected test vectors. Never derive expected results from the implementation under test.
- Treat browser workers, project archives, imported vectors, generated C, and compiler assets as trust boundaries. Validate protocol versions, IDs, revisions, sizes, digests, resource limits, and allowed runtime imports before use.
- Keep simulation, compilation, and execution isolated from the UI thread; cancellation, stale-result rejection, bounded traces, and preservation of last successful artifacts are required behavior.
- A feature is incomplete until its spec-linked fixture/check and required evidence are present. Report unavailable browsers, toolchains, measurements, or checks explicitly; do not imply a gate passed.
