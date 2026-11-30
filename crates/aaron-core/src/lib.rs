//! Aaron core engine library.
//!
//! T01: schema contracts, IR skeleton and minimal C AST interfaces.
//! T02: C generator, harness generator and native execution tests.
//! T05: full P1 semantic engine — IR types, graph validator, reference
//!      interpreter, scheduler and calibration support.
//! T06: transactional project/dictionary editing — archive validation,
//!      migration backup, full DictionaryEntry P1 types, project document
//!      helpers and physical↔raw conversion.
//! T07: Full P1 C generation (all block kinds, stateful function emission,
//!      Build_Fingerprint and symbol validation).
//! T08: Harness lifecycle, oracle verdicts and trace transport — typed
//!      harness descriptor/driver, authored suites, sparse-stimulus ZOH,
//!      calibration timelines, Run_Fingerprint caching, MIL suite runner
//!      and bounded scope chunks with backpressure.

pub mod c_ast;
pub mod calibration;
pub mod codegen;
pub mod harness;
pub mod interpreter;
pub mod ir;
pub mod library;
pub mod project;
pub mod scheduler;
pub mod schema;
pub mod validate;

/// Engine version string embedded in every generated source file header comment
/// and in the Wasm module identity report.
///
/// Updated to T08 to reflect the addition of harness lifecycle, oracle verdicts
/// and trace transport.
/// Using a single constant here ensures native and Wasm builds always embed
/// the same string, satisfying the byte-identical generated-source parity
/// requirement (ARN-WASM-001.06) when the same model and settings are used.
pub const ENGINE_VERSION: &str = "0.1.0-t08";
