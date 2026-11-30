//! Per-type C emission shared by the P0 and P1 generators.
//!
//! Every expression here has the same semantics as the matching
//! [`SignalValue`] operation in the reference interpreter:
//!
//! - integer add/subtract saturate at the type bounds (widen to a type that
//!   holds the exact result; 64-bit types use overflow-guarded ternaries);
//! - float add/subtract are plain IEEE-754 (guarded by `FLT_EVAL_METHOD == 0`);
//! - casts saturate when narrowing, truncate float → integer toward zero and
//!   map NaN to 0.

use std::collections::BTreeSet;

use crate::ir::SignalValue;
use crate::schema::types::{Model, ScalarType};

/// `<stdint.h>` macro naming the minimum of a signed integer type.
pub fn min_macro(ty: ScalarType) -> Option<&'static str> {
    Some(match ty {
        ScalarType::I8 => "INT8_MIN",
        ScalarType::I16 => "INT16_MIN",
        ScalarType::I32 => "INT32_MIN",
        ScalarType::I64 => "INT64_MIN",
        _ => return None,
    })
}

/// `<stdint.h>` macro naming the maximum of an integer type.
pub fn max_macro(ty: ScalarType) -> Option<&'static str> {
    Some(match ty {
        ScalarType::I8 => "INT8_MAX",
        ScalarType::U8 => "UINT8_MAX",
        ScalarType::I16 => "INT16_MAX",
        ScalarType::U16 => "UINT16_MAX",
        ScalarType::I32 => "INT32_MAX",
        ScalarType::U32 => "UINT32_MAX",
        ScalarType::I64 => "INT64_MAX",
        ScalarType::U64 => "UINT64_MAX",
        _ => return None,
    })
}

/// Minimum of an integer type as a C expression of that type.
fn min_value(ty: ScalarType) -> String {
    min_macro(ty).map_or_else(|| format!("({})0", ty.c_name()), str::to_string)
}

/// C literal for `v`, of exactly `v`'s type.
///
/// Floats use Rust's shortest round-trip scientific form (`1.5e0f`), which a
/// correctly rounding C compiler parses back to the identical value.
pub fn c_literal(v: &SignalValue) -> String {
    let ty = v.signal_type();
    match *v {
        SignalValue::Bool(b) => if b { "true" } else { "false" }.to_string(),
        SignalValue::F32(f) => format!("{f:e}f"),
        SignalValue::F64(f) => format!("{f:e}"),
        _ => {
            let n = v.as_i128().unwrap();
            if Some(n) == ty.int_range().map(|r| r.0) && ty.int_range().unwrap().0 != 0 {
                return min_macro(ty).unwrap().to_string(); // e.g. INT64_MIN has no literal form
            }
            match ty {
                ScalarType::I64 => format!("INT64_C({n})"),
                ScalarType::U64 => format!("UINT64_C({n})"),
                ScalarType::U32 => format!("(uint32_t){n}U"),
                _ => format!("({}){n}", ty.c_name()),
            }
        }
    }
}

/// Saturating (integer) or IEEE (float) `a op b` in type `ty`, `op` being `+`
/// or `-`. Returns an optional temporary declaration (named `tmp`) and the
/// result expression. `a` and `b` must be side-effect-free variable names.
pub fn emit_arith(ty: ScalarType, op: char, a: &str, b: &str, tmp: &str) -> (Option<String>, String) {
    debug_assert!(op == '+' || op == '-');
    let t = ty.c_name();
    match ty {
        ScalarType::F32 | ScalarType::F64 | ScalarType::Bool => (None, format!("({a} {op} {b})")),
        ScalarType::I64 => (
            None,
            if op == '+' {
                format!(
                    "(({b} > 0) && ({a} > INT64_MAX - {b})) ? INT64_MAX \
                     : (({b} < 0) && ({a} < INT64_MIN - {b})) ? INT64_MIN : ({a} + {b})"
                )
            } else {
                format!(
                    "(({b} < 0) && ({a} > INT64_MAX + {b})) ? INT64_MAX \
                     : (({b} > 0) && ({a} < INT64_MIN + {b})) ? INT64_MIN : ({a} - {b})"
                )
            },
        ),
        ScalarType::U64 => (
            None,
            if op == '+' {
                format!("({a} > UINT64_MAX - {b}) ? UINT64_MAX : ({a} + {b})")
            } else {
                format!("({a} < {b}) ? (uint64_t)0 : ({a} - {b})")
            },
        ),
        _ => {
            // A signed type at least twice as wide holds any sum or difference
            // exactly (signed, so unsigned subtraction cannot wrap).
            let wide = if ty.size_bytes() <= 2 { "int32_t" } else { "int64_t" };
            let decl = format!("{wide} {tmp} = (({wide}){a} {op} ({wide}){b});");
            let (lo_cmp, lo_val) = match min_macro(ty) {
                Some(m) => (format!("({wide}){m}"), m.to_string()),
                None => (format!("({wide})0"), format!("({t})0")),
            };
            let max = max_macro(ty).unwrap();
            let expr = format!(
                "({tmp} < {lo_cmp}) ? {lo_val} : ({tmp} > ({wide}){max}) ? {max} : ({t}){tmp}"
            );
            (Some(decl), expr)
        }
    }
}

/// Cast `in_var` from `src` to `dst` with saturation. Returns an optional
/// temporary declaration (named `tmp`) and the result expression, or `None`
/// for numeric → bool (forbidden: use Compare).
pub fn emit_cast(src: ScalarType, dst: ScalarType, in_var: &str, tmp: &str) -> Option<(Option<String>, String)> {
    let t = dst.c_name();
    if src == dst {
        return Some((None, in_var.to_string()));
    }
    if src == ScalarType::Bool {
        // The validator rejects this; kept as a safe fallback.
        return Some((None, format!("({in_var}) ? ({t})1 : ({t})0")));
    }
    if dst == ScalarType::Bool {
        return None;
    }
    if dst.is_float() {
        return Some((None, format!("({t})({in_var})")));
    }
    let (dlo, dhi) = dst.int_range().unwrap();
    let max = max_macro(dst).unwrap();
    if src.is_float() {
        let f = src.c_name();
        let lo_cmp = min_macro(dst).unwrap_or("0");
        return Some((
            None,
            format!(
                "({in_var} != {in_var}) ? ({t})0 \
                 : ({in_var} <= ({f}){lo_cmp}) ? {lo_val} \
                 : ({in_var} >= ({f}){max}) ? {max} : ({t})({in_var})",
                lo_val = min_value(dst)
            ),
        ));
    }
    let (slo, shi) = src.int_range().unwrap();
    if dlo <= slo && shi <= dhi {
        return Some((None, format!("({t})({in_var})"))); // widening: always exact
    }
    if src == ScalarType::U64 {
        return Some((None, format!("({in_var} > (uint64_t){max}) ? {max} : ({t})({in_var})")));
    }
    if dst == ScalarType::U64 {
        return Some((None, format!("({in_var} < 0) ? (uint64_t)0 : (uint64_t)({in_var})")));
    }
    // Every remaining pair fits in int64_t (int32_t when both are ≤ 16-bit).
    let wide = if src.size_bytes() <= 2 && dst.size_bytes() <= 2 { "int32_t" } else { "int64_t" };
    let mut expr = String::new();
    if dlo > slo {
        expr.push_str(&format!("({tmp} < ({wide}){dlo}) ? ({t}){dlo} : "));
    }
    if dhi < shi {
        expr.push_str(&format!("({tmp} > ({wide}){dhi}) ? ({t}){dhi} : "));
    }
    expr.push_str(&format!("({t}){tmp}"));
    Some((Some(format!("{wide} {tmp} = ({wide})({in_var});")), expr))
}

/// Scalar types used by any port of `model`.
pub fn used_types(model: &Model) -> BTreeSet<ScalarType> {
    model.blocks.iter().flat_map(|b| b.ports.iter().map(|p| p.signal_type)).collect()
}

/// `_Static_assert`s pinning the target assumptions the generated arithmetic
/// relies on (ARN-EMIT-002.02).
pub fn emit_static_asserts(types: &BTreeSet<ScalarType>) -> String {
    let mut s = String::new();
    let mut assert = |cond: &str, msg: &str| {
        s.push_str(&format!("_Static_assert({cond},\n    \"aaron: {msg}\");\n"));
    };
    // int16_t / uint8_t first, in their historical order and wording.
    if types.contains(&ScalarType::I16) {
        assert("sizeof(int16_t) == 2", "int16_t must be exactly 2 bytes on this target");
        assert("sizeof(int32_t) == 4", "int32_t safe widened intermediate must be 4 bytes");
        assert("INT16_MIN == -32768", "int16_t lower bound must be -32768");
        assert("INT16_MAX == 32767", "int16_t upper bound must be 32767");
    }
    if types.contains(&ScalarType::U8) {
        assert("sizeof(uint8_t) == 1", "uint8_t must be exactly 1 byte on this target");
        assert("UINT8_MAX == 255", "uint8_t upper bound must be 255");
    }
    for ty in types.iter().filter(|t| t.is_int() && !matches!(t, ScalarType::I16 | ScalarType::U8)) {
        let (n, c) = (ty.size_bytes(), ty.c_name());
        let unit = if n == 1 { "byte" } else { "bytes" };
        assert(&format!("sizeof({c}) == {n}"), &format!("{c} must be exactly {n} {unit} on this target"));
    }
    if types.iter().any(|t| t.is_float()) {
        s.push_str("#include <float.h>\n");
        let mut assert = |cond: &str, msg: &str| {
            s.push_str(&format!("_Static_assert({cond},\n    \"aaron: {msg}\");\n"));
        };
        assert(
            "FLT_EVAL_METHOD == 0",
            "float/double arithmetic must not use excess precision (MIL parity)",
        );
        if types.contains(&ScalarType::F32) {
            assert("sizeof(float) == 4 && FLT_MANT_DIG == 24", "float must be IEEE-754 binary32");
        }
        if types.contains(&ScalarType::F64) {
            assert("sizeof(double) == 8 && DBL_MANT_DIG == 53", "double must be IEEE-754 binary64");
        }
    }
    s
}
