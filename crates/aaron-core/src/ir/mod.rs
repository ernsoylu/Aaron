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

/// A runtime-typed P1 signal value.
///
/// Only Bool, I16 and U8 are allowed in P1 (design section 5).
/// Used by both the reference interpreter and test harnesses.
#[derive(Debug, Clone, PartialEq)]
pub enum SignalValue {
    Bool(bool),
    I16(i16),
    U8(u8),
}

impl SignalValue {
    /// Return the P1 schema type tag.
    pub fn signal_type(&self) -> ScalarType {
        match self {
            SignalValue::Bool(_) => ScalarType::Bool,
            SignalValue::I16(_) => ScalarType::I16,
            SignalValue::U8(_) => ScalarType::U8,
        }
    }

    /// Default (zero / false) value for a given type.
    pub fn default_for(ty: &ScalarType) -> Self {
        match ty {
            ScalarType::Bool => SignalValue::Bool(false),
            ScalarType::I16 => SignalValue::I16(0),
            ScalarType::U8 => SignalValue::U8(0),
        }
    }

    /// Return the Boolean interpretation (non-zero → true).
    pub fn as_bool(&self) -> bool {
        match self {
            SignalValue::Bool(b) => *b,
            SignalValue::I16(v) => *v != 0,
            SignalValue::U8(v) => *v != 0,
        }
    }

    /// Cast to I16 with saturation; widening when source is U8.
    pub fn as_i16_saturate(&self) -> i16 {
        match self {
            SignalValue::I16(v) => *v,
            SignalValue::U8(v) => *v as i16,         // u8 always fits
            SignalValue::Bool(_) => panic!("Bool cannot be saturate-cast to i16 (use Compare)"),
        }
    }

    /// Cast to U8 with saturation; narrowing when source is I16.
    pub fn as_u8_saturate(&self) -> u8 {
        match self {
            SignalValue::U8(v) => *v,
            SignalValue::I16(v) => {
                let vv = *v;
                if vv < 0 { 0 } else if vv > 255 { 255 } else { vv as u8 }
            }
            SignalValue::Bool(_) => panic!("Bool cannot be saturate-cast to u8 (use Compare)"),
        }
    }

    /// Saturating addition in the common P1 integer types.
    ///
    /// Both operands must carry the same type; widening happens internally.
    pub fn add_saturate(lhs: &SignalValue, rhs: &SignalValue) -> SignalValue {
        match (lhs, rhs) {
            (SignalValue::I16(a), SignalValue::I16(b)) => {
                // Widen to i32, add, saturate-narrow to i16.
                let w = (*a as i32) + (*b as i32);
                let clamped = if w < i16::MIN as i32 { i16::MIN }
                              else if w > i16::MAX as i32 { i16::MAX }
                              else { w as i16 };
                SignalValue::I16(clamped)
            }
            (SignalValue::U8(a), SignalValue::U8(b)) => {
                // Widen to u32, add, saturate-narrow to u8.
                let w = (*a as u32) + (*b as u32);
                let clamped = if w > u8::MAX as u32 { u8::MAX } else { w as u8 };
                SignalValue::U8(clamped)
            }
            _ => panic!("add_saturate: incompatible or Bool types"),
        }
    }

    /// Saturating subtraction in the common P1 integer types.
    pub fn sub_saturate(lhs: &SignalValue, rhs: &SignalValue) -> SignalValue {
        match (lhs, rhs) {
            (SignalValue::I16(a), SignalValue::I16(b)) => {
                let w = (*a as i32) - (*b as i32);
                let clamped = if w < i16::MIN as i32 { i16::MIN }
                              else if w > i16::MAX as i32 { i16::MAX }
                              else { w as i16 };
                SignalValue::I16(clamped)
            }
            (SignalValue::U8(a), SignalValue::U8(b)) => {
                // Widen to signed i32 to allow negative intermediate, then clamp to [0, 255].
                let w = (*a as i32) - (*b as i32);
                let clamped = if w < 0 { 0u8 } else { w as u8 };
                SignalValue::U8(clamped)
            }
            _ => panic!("sub_saturate: incompatible or Bool types"),
        }
    }

    /// Cast with saturation to the given target type.
    ///
    /// Bool → integer casts are forbidden (use Compare or Switch).
    pub fn cast_to(&self, target: &ScalarType) -> SignalValue {
        match (self, target) {
            (SignalValue::Bool(b), ScalarType::Bool) => SignalValue::Bool(*b),
            (SignalValue::I16(v), ScalarType::I16) => SignalValue::I16(*v),
            (SignalValue::U8(v), ScalarType::U8) => SignalValue::U8(*v),
            (SignalValue::I16(v), ScalarType::U8) => {
                let vv = *v;
                if vv < 0 { SignalValue::U8(0) } else if vv > 255 { SignalValue::U8(255) } else { SignalValue::U8(vv as u8) }
            }
            (SignalValue::U8(v), ScalarType::I16) => SignalValue::I16(*v as i16), // widening
            _ => panic!("unsupported cast (should be caught by validator): {:?} → {:?}", self, target),
        }
    }

    /// Clamp to [lower, upper] inclusive.
    ///
    /// All three values must carry the same type.
    pub fn saturate(input: &SignalValue, lower: &SignalValue, upper: &SignalValue) -> SignalValue {
        match (input, lower, upper) {
            (SignalValue::I16(v), SignalValue::I16(lo), SignalValue::I16(hi)) => {
                SignalValue::I16((*v).max(*lo).min(*hi))
            }
            (SignalValue::U8(v), SignalValue::U8(lo), SignalValue::U8(hi)) => {
                SignalValue::U8((*v).max(*lo).min(*hi))
            }
            (SignalValue::Bool(v), SignalValue::Bool(lo), SignalValue::Bool(hi)) => {
                // Bool saturation: false <= true; clamp as 0/1.
                let iv   = *v as u8;
                let ilo  = *lo as u8;
                let ihi  = *hi as u8;
                SignalValue::Bool(iv.max(ilo).min(ihi) != 0)
            }
            _ => panic!("saturate: type mismatch (should be caught by validator)"),
        }
    }

    /// Bitwise AND for U8 operands.
    pub fn bitwise_and_u8(lhs: &SignalValue, rhs: &SignalValue) -> SignalValue {
        match (lhs, rhs) {
            (SignalValue::U8(a), SignalValue::U8(b)) => SignalValue::U8(*a & *b),
            _ => panic!("bitwise_and_u8: non-u8 operands"),
        }
    }
}

impl std::fmt::Display for SignalValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignalValue::Bool(b) => write!(f, "{b}"),
            SignalValue::I16(v) => write!(f, "{v}"),
            SignalValue::U8(v) => write!(f, "{v}"),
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
}

impl CompareOp {
    pub fn apply(&self, lhs: &SignalValue, rhs: &SignalValue) -> bool {
        match (lhs, rhs) {
            (SignalValue::I16(a), SignalValue::I16(b)) => match self {
                CompareOp::GreaterEq => a >= b,
                CompareOp::LessEq    => a <= b,
                CompareOp::NotEq     => a != b,
            },
            (SignalValue::U8(a), SignalValue::U8(b)) => match self {
                CompareOp::GreaterEq => a >= b,
                CompareOp::LessEq    => a <= b,
                CompareOp::NotEq     => a != b,
            },
            (SignalValue::Bool(a), SignalValue::Bool(b)) => match self {
                CompareOp::GreaterEq => (*a as u8) >= (*b as u8),
                CompareOp::LessEq    => (*a as u8) <= (*b as u8),
                CompareOp::NotEq     => a != b,
            },
            _ => panic!("compare: type mismatch (should be caught by validator)"),
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            ">=" => Some(CompareOp::GreaterEq),
            "<=" => Some(CompareOp::LessEq),
            "!=" => Some(CompareOp::NotEq),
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
    /// Bitwise AND (U8 only).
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
        assert_eq!(SignalValue::bitwise_and_u8(&a, &b), SignalValue::U8(0x80));

        // 0x7F & 0x80 = 0x00
        let c = SignalValue::U8(0x7F);
        assert_eq!(SignalValue::bitwise_and_u8(&c, &b), SignalValue::U8(0x00));
    }

    #[test]
    fn p1_signal_value_type_tag() {
        assert_eq!(SignalValue::Bool(true).signal_type(), ScalarType::Bool);
        assert_eq!(SignalValue::I16(0).signal_type(), ScalarType::I16);
        assert_eq!(SignalValue::U8(0).signal_type(), ScalarType::U8);
    }
}
