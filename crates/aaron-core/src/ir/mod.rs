//! Intermediate representation (IR) for validated Aaron function graphs.
//!
//! T05: full P1 IR — typed nodes, per-port feedthrough, signal values and state slots.
//!
//! The IR is derived from a `Model` via `validate::validate_model` and is NOT
//! stored in the project document. It is recomputed on demand from the latest
//! committed schema revision.
//!
//! Signal identifiers in `IrNodeKind` are OUTPUT PORT IDs of the blocks that
//! produce those signals.  This matches the C generator convention: each block
//! writes to a named temporary keyed by its output port ID.

use std::collections::BTreeMap;

use crate::schema::types::{ScalarType, StableId};

// ---------------------------------------------------------------------------
// Signal value
// ---------------------------------------------------------------------------

/// A runtime-typed signal value, one variant per [`ScalarType`].
///
/// Integer arithmetic widens to `i128` and saturates at the type bounds; float
/// arithmetic is plain IEEE-754. Every operation mirrors the C emitted by the
/// P1 generator, so MIL and compiled-C results agree bit for bit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SignalValue {
    Bool(bool),
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F32(f32),
    F64(f64),
}

impl SignalValue {
    /// Return the schema type tag.
    pub fn signal_type(&self) -> ScalarType {
        match self {
            SignalValue::Bool(_) => ScalarType::Bool,
            SignalValue::I8(_) => ScalarType::I8,
            SignalValue::U8(_) => ScalarType::U8,
            SignalValue::I16(_) => ScalarType::I16,
            SignalValue::U16(_) => ScalarType::U16,
            SignalValue::I32(_) => ScalarType::I32,
            SignalValue::U32(_) => ScalarType::U32,
            SignalValue::I64(_) => ScalarType::I64,
            SignalValue::U64(_) => ScalarType::U64,
            SignalValue::F32(_) => ScalarType::F32,
            SignalValue::F64(_) => ScalarType::F64,
        }
    }

    /// Default (zero / false) value for a given type.
    pub fn default_for(ty: &ScalarType) -> Self {
        match ty {
            ScalarType::Bool => SignalValue::Bool(false),
            ScalarType::F32 => SignalValue::F32(0.0),
            ScalarType::F64 => SignalValue::F64(0.0),
            int => SignalValue::from_i128_saturating(0, *int),
        }
    }

    /// Integer payload widened to `i128`; `None` for bool and floats.
    pub fn as_i128(&self) -> Option<i128> {
        Some(match *self {
            SignalValue::I8(v) => v as i128,
            SignalValue::U8(v) => v as i128,
            SignalValue::I16(v) => v as i128,
            SignalValue::U16(v) => v as i128,
            SignalValue::I32(v) => v as i128,
            SignalValue::U32(v) => v as i128,
            SignalValue::I64(v) => v as i128,
            SignalValue::U64(v) => v as i128,
            SignalValue::Bool(_) | SignalValue::F32(_) | SignalValue::F64(_) => return None,
        })
    }

    /// Numeric payload as `f64` (bool → 0/1). Exact except for 64-bit
    /// integers beyond ±2^53, which round to nearest.
    pub fn as_f64(&self) -> f64 {
        match *self {
            SignalValue::Bool(b) => b as u8 as f64,
            SignalValue::F32(v) => v as f64,
            SignalValue::F64(v) => v,
            int => int.as_i128().unwrap() as f64,
        }
    }

    /// Integer value of type `ty`, clamped to its range.
    ///
    /// Panics if `ty` is not an integer type.
    pub fn from_i128_saturating(v: i128, ty: ScalarType) -> Self {
        let (lo, hi) = ty.int_range().unwrap_or_else(|| panic!("{ty:?} is not an integer type"));
        let v = v.clamp(lo, hi);
        match ty {
            ScalarType::I8 => SignalValue::I8(v as i8),
            ScalarType::U8 => SignalValue::U8(v as u8),
            ScalarType::I16 => SignalValue::I16(v as i16),
            ScalarType::U16 => SignalValue::U16(v as u16),
            ScalarType::I32 => SignalValue::I32(v as i32),
            ScalarType::U32 => SignalValue::U32(v as u32),
            ScalarType::I64 => SignalValue::I64(v as i64),
            ScalarType::U64 => SignalValue::U64(v as u64),
            ScalarType::Bool | ScalarType::F32 | ScalarType::F64 => unreachable!(),
        }
    }

    /// Parse a JSON parameter or stimulus value as type `ty`.
    ///
    /// Integers must be whole numbers within the type's range; floats must be
    /// finite (JSON cannot express NaN/inf) and, for `f32`, within its range.
    pub fn from_json(json: &serde_json::Value, ty: &ScalarType) -> Result<Self, String> {
        use serde_json::Value;
        let t = *ty;
        match json {
            Value::Bool(b) if t == ScalarType::Bool => Ok(SignalValue::Bool(*b)),
            Value::Number(n) if t.is_float() => {
                let v = n.as_f64().ok_or_else(|| format!("expected a number, got {n}"))?;
                if t == ScalarType::F64 {
                    Ok(SignalValue::F64(v))
                } else if v.abs() > f32::MAX as f64 {
                    Err(format!("value {v} out of float range"))
                } else {
                    Ok(SignalValue::F32(v as f32))
                }
            }
            Value::Number(n) if t.is_int() => {
                let v = match (n.as_i64(), n.as_u64()) {
                    (Some(i), _) => i as i128,
                    (None, Some(u)) => u as i128,
                    (None, None) => return Err(format!("expected an integer, got {n}")),
                };
                let (lo, hi) = t.int_range().unwrap();
                if v < lo || v > hi {
                    return Err(format!("value {v} out of {} range [{lo}, {hi}]", t.c_name()));
                }
                Ok(SignalValue::from_i128_saturating(v, t))
            }
            _ => Err(format!("type mismatch: cannot parse {json} as {}", t.c_name())),
        }
    }

    /// JSON form (inverse of `from_json`); non-finite floats become the
    /// strings `"NaN"`, `"Infinity"` and `"-Infinity"`.
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        let float = |v: f64| {
            if v.is_finite() { json!(v) }
            else if v.is_nan() { json!("NaN") }
            else if v > 0.0 { json!("Infinity") }
            else { json!("-Infinity") }
        };
        match *self {
            SignalValue::Bool(b) => json!(b),
            SignalValue::F32(v) => float(v as f64),
            SignalValue::F64(v) => float(v),
            int => {
                let n = int.as_i128().unwrap();
                if n < 0 { json!(n as i64) } else { json!(n as u64) }
            }
        }
    }

    /// Return the Boolean interpretation (non-zero → true).
    pub fn as_bool(&self) -> bool {
        match *self {
            SignalValue::Bool(b) => b,
            SignalValue::F32(v) => v != 0.0,
            SignalValue::F64(v) => v != 0.0,
            int => int.as_i128() != Some(0),
        }
    }

    /// Ordering of two values of the same type (`None` if either is NaN).
    ///
    /// Panics on a type mismatch (the validator rejects mixed-type wiring).
    pub fn partial_cmp_same(&self, other: &SignalValue) -> Option<std::cmp::Ordering> {
        assert_eq!(
            self.signal_type(),
            other.signal_type(),
            "compare: type mismatch (should be caught by validator)"
        );
        match (*self, *other) {
            (SignalValue::Bool(a), SignalValue::Bool(b)) => Some(a.cmp(&b)),
            (SignalValue::F32(a), SignalValue::F32(b)) => a.partial_cmp(&b),
            (SignalValue::F64(a), SignalValue::F64(b)) => a.partial_cmp(&b),
            (a, b) => Some(a.as_i128().unwrap().cmp(&b.as_i128().unwrap())),
        }
    }

    fn arith(
        lhs: &SignalValue,
        rhs: &SignalValue,
        what: &str,
        int_op: fn(i128, i128) -> i128,
        f32_op: fn(f32, f32) -> f32,
        f64_op: fn(f64, f64) -> f64,
    ) -> SignalValue {
        let ty = lhs.signal_type();
        assert!(
            ty == rhs.signal_type() && ty != ScalarType::Bool,
            "{what}: incompatible or Bool types"
        );
        match (*lhs, *rhs) {
            (SignalValue::F32(a), SignalValue::F32(b)) => SignalValue::F32(f32_op(a, b)),
            (SignalValue::F64(a), SignalValue::F64(b)) => SignalValue::F64(f64_op(a, b)),
            // i128 holds any sum/difference of two 64-bit operands exactly.
            (a, b) => SignalValue::from_i128_saturating(
                int_op(a.as_i128().unwrap(), b.as_i128().unwrap()),
                ty,
            ),
        }
    }

    /// Addition: saturating for integers, IEEE-754 for floats.
    pub fn add_saturate(lhs: &SignalValue, rhs: &SignalValue) -> SignalValue {
        Self::arith(lhs, rhs, "add_saturate", |a, b| a + b, |a, b| a + b, |a, b| a + b)
    }

    /// Subtraction: saturating for integers, IEEE-754 for floats.
    pub fn sub_saturate(lhs: &SignalValue, rhs: &SignalValue) -> SignalValue {
        Self::arith(lhs, rhs, "sub_saturate", |a, b| a - b, |a, b| a - b, |a, b| a - b)
    }

    /// Cast to `target`.
    ///
    /// - integer → integer: saturate to the target range;
    /// - float → integer: truncate toward zero, saturate, NaN → 0;
    /// - integer/float → float: round to nearest.
    ///
    /// Bool ↔ numeric casts are forbidden (use Compare or Switch).
    pub fn cast_to(&self, target: &ScalarType) -> SignalValue {
        let t = *target;
        match (*self, t) {
            (SignalValue::Bool(b), ScalarType::Bool) => SignalValue::Bool(b),
            (SignalValue::Bool(_), _) | (_, ScalarType::Bool) => panic!(
                "unsupported cast (should be caught by validator): {self:?} → {t:?}"
            ),
            (SignalValue::F32(v), ScalarType::F32) => SignalValue::F32(v),
            (SignalValue::F32(v), ScalarType::F64) => SignalValue::F64(v as f64),
            (SignalValue::F64(v), ScalarType::F32) => SignalValue::F32(v as f32),
            (SignalValue::F64(v), ScalarType::F64) => SignalValue::F64(v),
            (src, ScalarType::F32) => SignalValue::F32(src.as_i128().unwrap() as f32),
            (src, ScalarType::F64) => SignalValue::F64(src.as_i128().unwrap() as f64),
            (src, int) => {
                // `as i128` truncates toward zero, saturates and maps NaN to 0.
                let wide = match src {
                    SignalValue::F32(v) => (v as f64) as i128,
                    SignalValue::F64(v) => v as i128,
                    _ => src.as_i128().unwrap(),
                };
                SignalValue::from_i128_saturating(wide, int)
            }
        }
    }

    /// Clamp to [lower, upper] inclusive, exactly like the generated C
    /// `(v < lo) ? lo : (v > hi) ? hi : v` (a NaN input passes through).
    ///
    /// All three values must carry the same type.
    pub fn saturate(input: &SignalValue, lower: &SignalValue, upper: &SignalValue) -> SignalValue {
        use std::cmp::Ordering::Less;
        if input.partial_cmp_same(lower) == Some(Less) {
            *lower
        } else if upper.partial_cmp_same(input) == Some(Less) {
            *upper
        } else {
            *input
        }
    }

    /// Bitwise AND of two values of the same integer type.
    pub fn bitwise_and(lhs: &SignalValue, rhs: &SignalValue) -> SignalValue {
        let ty = lhs.signal_type();
        assert!(
            ty == rhs.signal_type() && ty.is_int(),
            "bitwise_and: operands must share an integer type"
        );
        // Two's-complement AND of sign-extended values stays within the type.
        SignalValue::from_i128_saturating(lhs.as_i128().unwrap() & rhs.as_i128().unwrap(), ty)
    }
}

impl std::fmt::Display for SignalValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignalValue::Bool(b) => write!(f, "{b}"),
            SignalValue::F32(v) => write!(f, "{v}"),
            SignalValue::F64(v) => write!(f, "{v}"),
            int => write!(f, "{}", int.as_i128().unwrap()),
        }
    }
}

/// A map from output port ID to its current signal value.
pub type SignalMap = BTreeMap<StableId, SignalValue>;

// ---------------------------------------------------------------------------
// Compare operator
// ---------------------------------------------------------------------------

/// Comparison operators available in the P1 `Compare` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareOp {
    /// `>=`
    GreaterEq,
    /// `<=`
    LessEq,
    /// `!=`
    NotEq,
    /// `<`
    Less,
    /// `>`
    Greater,
    /// `==`
    Eq,
}

impl CompareOp {
    /// Same result as the C operator, including NaN (only `!=` is true).
    pub fn apply(&self, lhs: &SignalValue, rhs: &SignalValue) -> bool {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let ord = lhs.partial_cmp_same(rhs);
        match self {
            CompareOp::GreaterEq => matches!(ord, Some(Greater | Equal)),
            CompareOp::LessEq => matches!(ord, Some(Less | Equal)),
            CompareOp::NotEq => ord != Some(Equal),
            CompareOp::Less => ord == Some(Less),
            CompareOp::Greater => ord == Some(Greater),
            CompareOp::Eq => ord == Some(Equal),
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            ">=" => Some(CompareOp::GreaterEq),
            "<=" => Some(CompareOp::LessEq),
            "!=" => Some(CompareOp::NotEq),
            "<" => Some(CompareOp::Less),
            ">" => Some(CompareOp::Greater),
            "==" => Some(CompareOp::Eq),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// IR node kind
// ---------------------------------------------------------------------------

/// The operation performed by one IR node.
///
/// Signal references are OUTPUT PORT IDs of the producing blocks.
#[derive(Debug, Clone, PartialEq)]
pub enum IrNodeKind {
    /// Function input — value arrives from the caller's input map.
    Inport,
    /// Fixed constant value embedded at compile time.
    Constant { value: SignalValue },
    /// Reads from the calibration snapshot at the start of each tick.
    Parameter { param_id: StableId },
    /// Integer add: widen, add, saturate-narrow to output type.
    Add { lhs: StableId, rhs: StableId },
    /// Integer subtract: widen, subtract, saturate-narrow to output type.
    Subtract { lhs: StableId, rhs: StableId },
    /// Clamp to [lower, upper] inclusive.
    Saturation {
        input: StableId,
        lower: SignalValue,
        upper: SignalValue,
    },
    /// Type conversion with saturation before narrowing.
    Cast { input: StableId },
    /// Boolean AND.
    BoolAnd { lhs: StableId, rhs: StableId },
    /// Boolean OR.
    BoolOr { lhs: StableId, rhs: StableId },
    /// Boolean NOT.
    BoolNot { input: StableId },
    /// Compare two equally typed values → Bool.
    Compare {
        lhs: StableId,
        rhs: StableId,
        op: CompareOp,
    },
    /// `control ? true_branch : false_branch`
    Switch {
        control: StableId,
        true_branch: StableId,
        false_branch: StableId,
    },
    /// Bitwise AND (integer types).
    BitwiseAnd { lhs: StableId, rhs: StableId },
    /// Unit Delay: output = previous tick's saved state.
    ///
    /// `state_id`     — block stable ID used as the key in the state map.
    /// `input_signal` — output port ID of the signal staged as next-tick state.
    /// `initial_value`— returned on tick 0 (before any state is committed).
    UnitDelay {
        state_id: StableId,
        input_signal: StableId,
        initial_value: SignalValue,
    },
    /// Passthrough with scope recording.
    Probe { input: StableId },
    /// Library block (`crate::library`); `inputs` are the driving output
    /// ports in port order. State, if any, is keyed by the source block ID.
    Lib { op: crate::library::LibOp, inputs: Vec<StableId> },
}

// ---------------------------------------------------------------------------
// IR node
// ---------------------------------------------------------------------------

/// One block evaluation step in the validated IR.
#[derive(Debug, Clone, PartialEq)]
pub struct IrNode {
    /// Source block ID from the schema model.
    pub source_block_id: StableId,
    /// Topological evaluation order (0-based, ties broken by stable ID lex).
    pub eval_order: usize,
    /// Operation to perform.
    pub kind: IrNodeKind,
    /// Output port ID — the key under which this node's result is stored
    /// in the signal map after evaluation.
    pub output_port_id: StableId,
    /// Declared type of the output signal.
    pub output_type: ScalarType,
}

// ---------------------------------------------------------------------------
// IR graph
// ---------------------------------------------------------------------------

/// A fully validated and scheduled function graph ready for interpretation.
///
/// Built by `validate::validate_model`. Outport blocks are excluded from
/// `nodes`; the final output is identified by `output_signal`.
#[derive(Debug, Clone)]
pub struct IrGraph {
    /// Source model ID.
    pub model_id: StableId,
    /// Source model name (C symbol root).
    pub model_name: String,
    /// Nodes in topological evaluation order (Inport nodes first, then
    /// combinational, Unit Delay outputs early since they have no DFT deps).
    pub nodes: Vec<IrNode>,
    /// Output port IDs of Inport blocks, in stable block ID order.
    /// The interpreter caller provides input values keyed by these IDs.
    pub input_port_ids: Vec<StableId>,
    /// Output port ID of the signal driving the single Outport.
    pub output_signal: StableId,
    /// Declared return type.
    pub output_type: ScalarType,
    /// Initial values for Unit Delay state slots, keyed by block ID.
    pub state_initial_values: BTreeMap<StableId, SignalValue>,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p1_signal_value_add_i16_saturates_positive() {
        // 32000 + 2000 = 34000 → clamp to INT16_MAX = 32767
        let a = SignalValue::I16(32000);
        let b = SignalValue::I16(2000);
        assert_eq!(SignalValue::add_saturate(&a, &b), SignalValue::I16(32767));
    }

    #[test]
    fn p1_signal_value_sub_i16_saturates_negative() {
        // -32000 - 2000 = -34000 → clamp to INT16_MIN = -32768
        let a = SignalValue::I16(-32000);
        let b = SignalValue::I16(2000);
        assert_eq!(SignalValue::sub_saturate(&a, &b), SignalValue::I16(-32768));
    }

    #[test]
    fn p1_signal_value_add_u8_saturates() {
        // 250 + 10 = 260 → clamp to UINT8_MAX = 255
        let a = SignalValue::U8(250);
        let b = SignalValue::U8(10);
        assert_eq!(SignalValue::add_saturate(&a, &b), SignalValue::U8(255));
    }

    #[test]
    fn p1_signal_value_sub_u8_clamps_at_zero() {
        // 0 - 1 = -1 → clamp to 0
        let a = SignalValue::U8(0);
        let b = SignalValue::U8(1);
        assert_eq!(SignalValue::sub_saturate(&a, &b), SignalValue::U8(0));
    }

    #[test]
    fn p1_signal_value_cast_neg1_to_u8() {
        // -1 (i16) → clamp to [0,255] → 0
        let v = SignalValue::I16(-1);
        assert_eq!(v.cast_to(&ScalarType::U8), SignalValue::U8(0));
    }

    #[test]
    fn p1_signal_value_cast_300_to_u8() {
        // 300 (i16) → clamp to [0,255] → 255
        let v = SignalValue::I16(300);
        assert_eq!(v.cast_to(&ScalarType::U8), SignalValue::U8(255));
    }

    #[test]
    fn p1_signal_value_cast_u8_to_i16_widening() {
        // 200 (u8) → i16 widening = 200
        let v = SignalValue::U8(200);
        assert_eq!(v.cast_to(&ScalarType::I16), SignalValue::I16(200));
    }

    #[test]
    fn p1_signal_value_saturation_clamps_correctly() {
        // Clamp 150 to [0, 100] → 100
        let input = SignalValue::I16(150);
        let lo = SignalValue::I16(0);
        let hi = SignalValue::I16(100);
        assert_eq!(SignalValue::saturate(&input, &lo, &hi), SignalValue::I16(100));

        // Clamp -5 to [0, 100] → 0
        let input2 = SignalValue::I16(-5);
        assert_eq!(SignalValue::saturate(&input2, &lo, &hi), SignalValue::I16(0));

        // Clamp 42 to [0, 100] → 42
        let input3 = SignalValue::I16(42);
        assert_eq!(SignalValue::saturate(&input3, &lo, &hi), SignalValue::I16(42));
    }

    #[test]
    fn p1_signal_value_nested_sub_no_reassociation() {
        // 32767 - (32767 - (-1)) = 32767 - 32768 = -1 → 0 (saturated)
        //
        // Note: 32767 - (-1) = 32768 → saturates to 32767 at inner boundary.
        // Then 32767 - 32767 = 0.
        //
        // If reassociated: (32767 - 32767) - (-1) = 0 + 1 = 1 ← WRONG.
        //
        // This verifies each operator boundary is preserved (ARN-EMIT-002.02).
        let a = SignalValue::I16(32767);
        let b = SignalValue::I16(32767);
        let c = SignalValue::I16(-1);

        // inner = b - c = 32767 - (-1) = 32768 → saturates to 32767
        let inner = SignalValue::sub_saturate(&b, &c);
        assert_eq!(inner, SignalValue::I16(32767), "inner must saturate to INT16_MAX");

        // outer = a - inner = 32767 - 32767 = 0
        let outer = SignalValue::sub_saturate(&a, &inner);
        assert_eq!(outer, SignalValue::I16(0), "outer must be 0, not 1 (reassociation)");
    }

    #[test]
    fn p1_signal_value_compare_ops() {
        let a = SignalValue::I16(10);
        let b = SignalValue::I16(5);
        let eq = SignalValue::I16(10);

        assert!(CompareOp::GreaterEq.apply(&a, &b));    // 10 >= 5
        assert!(!CompareOp::GreaterEq.apply(&b, &a));   // 5 >= 10 → false
        assert!(CompareOp::LessEq.apply(&b, &a));       // 5 <= 10
        assert!(CompareOp::NotEq.apply(&a, &b));        // 10 != 5
        assert!(!CompareOp::NotEq.apply(&a, &eq));      // 10 != 10 → false
    }

    #[test]
    fn p1_signal_value_bitwise_and_u8() {
        // 0xFF & 0x80 = 0x80
        let a = SignalValue::U8(0xFF);
        let b = SignalValue::U8(0x80);
        assert_eq!(SignalValue::bitwise_and(&a, &b), SignalValue::U8(0x80));

        // 0x7F & 0x80 = 0x00
        let c = SignalValue::U8(0x7F);
        assert_eq!(SignalValue::bitwise_and(&c, &b), SignalValue::U8(0x00));
    }

    #[test]
    fn p1_signal_value_type_tag() {
        assert_eq!(SignalValue::Bool(true).signal_type(), ScalarType::Bool);
        assert_eq!(SignalValue::I16(0).signal_type(), ScalarType::I16);
        assert_eq!(SignalValue::U8(0).signal_type(), ScalarType::U8);
    }
}
