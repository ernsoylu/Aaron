//! C code generation for Aaron function models.
//!
//! T02: minimal Rust validator/generator, C AST printer, generated source/header
//! and typed harness for the F01 vertical slice.
//!
//! T07: Full P1 C generator supporting all P1 block kinds (Constant, Parameter,
//! Saturation, Cast, BoolAnd/Or/Not, Compare, Switch, BitwiseAnd, UnitDelay,
//! Probe), stateful function emission with caller-owned struct interfaces
//! (_Init + _Step), Build_Fingerprint computation and C symbol validation.
//!
//! The generator walks the validated `Model` graph, topologically sorts the
//! blocks, and emits C11 source that:
//! - Widens operands to a safe intermediate type before arithmetic.
//! - Saturates before narrowing (no undefined signed overflow).
//! - Preserves operator grouping with explicit parentheses.
//! - Guards target assumptions with `_Static_assert`.
//! - Annotates every emitted statement with `/* aaron:<block_id> */` source-map
//!   comments.

pub mod ctypes;
pub mod generator;
pub mod harness;
pub mod p1_generator;

pub use generator::{generate_bundle, GeneratedBundle, GeneratorError};
pub use harness::{generate_harness, HarnessVerdicts};
pub use p1_generator::{c_ident, check_source_map_ids, generate_p1_bundle, validate_c_symbol, with_unique_c_names, GeneratedP1Bundle, P1GeneratorError};
