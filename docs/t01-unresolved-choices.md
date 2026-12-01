# T01 — Unresolved Choices and Pinned Candidates

**Status:** T01 scaffold complete. The items below are open questions that must be
resolved (or explicitly deferred) before or during T02–T04.

---

## Rust toolchain

| Item | Candidate | Status |
|------|-----------|--------|
| Rust channel | `1.98` (stable, 2026-09-03) | ✅ Pinned in `rust-toolchain.toml` |
| `wasm32-unknown-unknown` target | Not yet compiled | ⚠️ Verify in T02 / E0 |
| `wasm-pack` / `wasm-bindgen` version | Not yet determined | ⚠️ Select in T02 |

---

## Browser C toolchain (largest unresolved feasibility risk)

The browser-hosted Clang/LLD toolchain is the core P0 feasibility gate
(`ARN-TOOL-001`). No specific distribution has been pinned yet.

**Options to evaluate in T02 / E1:**

| Option | Notes |
|--------|-------|
| Wasmer browser Clang demo | <https://wasmer.io/posts/clang-in-browser> — demonstrates in-browser Clang; redistribution license TBD |
| WASI SDK Wasm build | <https://github.com/WebAssembly/wasi-sdk> — produces a Wasm host toolchain; needs browser embedding approach |
| Emscripten-compiled Clang | Used by some browser IDE projects; large download |
| Custom minimal LLVM WebAssembly port | Highest effort; most control |

**Decision needed:** Which distribution, what pinned version, download size budget
(`ARN-TOOL-001.01`), required response headers (COOP/COEP for SharedArrayBuffer if
needed), redistribution license and sysroot/runtime asset list.

---

## Frontend packages

### Pinned candidates (committed in `apps/web/package.json`)

| Package | Candidate | Peer dependency notes |
|---------|-----------|----------------------|
| `react` | `18.3.1` | ✅ |
| `react-dom` | `18.3.1` | ✅ |
| `@mantine/core` | `7.11.1` | Requires `@emotion/react` and `@emotion/styled` |
| `@mantine/hooks` | `7.11.1` | ✅ |
| `reactflow` | `11.11.4` | ✅ |
| `react-dock` | `0.2.4` | ⚠️ **Compatibility risk**: last published 2017, peer dep on React <17. Installed via `legacy-peer-deps=true`. Actual React 18 compatibility unverified. |
| `@emotion/react` | `11.13.0` | ✅ |
| `@emotion/styled` | `11.13.0` | ✅ |
| `typescript` | `5.4.5` | ✅ |
| `ts-node` | `10.9.2` | ✅ |
| `@types/node` | `20.14.2` | ✅ |
| `@types/react` | `18.3.3` | ✅ |
| `@types/react-dom` | `18.3.0` | ✅ |

### Open issues to resolve in T04 / E2

- **`react-dock` React 18 compatibility:** The package was last updated for
  React 15–16. If it fails to render resizable edge docks under React 18
  (`ARN-UI-001`), it must be replaced with an actively maintained alternative
  (e.g. `react-resizable-panels`, `allotment`, or a custom dock built on
  Mantine/CSS). This decision must be made before P0 is claimed.
- **TypeScript types for `react-dock`:** No `@types/react-dock` package exists
  on npm. Inline type declarations will be needed if the package is kept.
- **Bundle / build toolchain:** No bundler (Vite, webpack, Parcel) has been
  chosen yet. This is needed for T04 to produce the browser prototype.
- **Zustand / state management:** Listed in the design as optional. Decide in T04.

---

## Schema

| Item | Decision |
|------|----------|
| Schema version | `aaron/1.0.0` |
| Tick counter encoding | Decimal string (BigInt-safe for JS) ✅ |
| Scale/bias encoding | Exact decimal string ✅ (for T05 when dictionary entries are added) |
| Canonical JSON | UTF-8 lexicographic key sort, preserve array order ✅ |
| UUID generation for stable IDs | No UUID library required in T01 (IDs are hand-assigned in fixtures). T02+ should use `uuid` crate if random IDs are needed. |
