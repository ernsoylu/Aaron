//! Block library beyond the core P1 kinds (see `block_list.md` §4–§10).
//!
//! Each library block is defined once here: its port/type rules, parameters,
//! reference (MIL) semantics, state and C lowering. The validator, interpreter
//! and P1 generator dispatch to this module through `IrNodeKind::Lib`.
//!
//! Every C expression below mirrors the matching Rust evaluation exactly, so
//! MIL and compiled-C results agree bit for bit (checked by `type_parity.rs`).
//!
//! Pinned edge semantics (block_list §5.1):
//! - integer arithmetic saturates; `MIN / -1` → MAX; `x / 0` → 0 for x = 0,
//!   else MAX (x > 0) or MIN (x < 0); `abs(MIN)` and `-MIN` → MAX;
//! - integer `rem` follows C truncation, `mod` takes the divisor's sign;
//!   a zero divisor returns the dividend; `x rem -1` → 0;
//! - floats are plain IEEE-754; Min/Max return the first input when the
//!   comparison is unordered (NaN); `round` is half away from zero;
//! - shifts use a constant count `0 ≤ n < width`; left shift is unsigned only
//!   (wraps), signed right shift sign-extends without implementation-defined C;
//! - stateful blocks compute their output first and update state after the
//!   whole tick is evaluated (output-before-update).

use std::cmp::Ordering::{self, Equal, Greater, Less};

use crate::codegen::ctypes::{c_literal, max_macro, min_macro};
use crate::ir::SignalValue;
use crate::schema::types::{Block, BlockKind, PortDirection, ScalarType};

/// Maximum Delay length and 1-D Lookup breakpoint count (bounded state/code).
pub const MAX_TABLE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundMode { Floor, Ceil, Round, Fix }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicOp { And, Or, Xor, Nand, Nor, Xnor }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOp { And, Or, Xor, Nand, Nor }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectMode { Change, Increase, Decrease }

/// A validated library operation with its parsed parameters.
#[derive(Debug, Clone, PartialEq)]
pub enum LibOp {
    Ground,
    Product,
    Divide,
    Gain(SignalValue),
    UnaryMinus,
    Abs,
    Sign,
    MinMax { max: bool },
    DeadZone { start: SignalValue, end: SignalValue },
    Modulo { modulo: bool },
    SaturationDynamic,
    Rounding(RoundMode),
    Logical(LogicOp),
    Bitwise(BitOp),
    BitNot,
    Shift { left: bool, n: u32 },
    Interval { lower: SignalValue, upper: SignalValue, lower_closed: bool, upper_closed: bool },
    Delay { init: Vec<SignalValue> },
    Detect { mode: DetectMode, init: SignalValue },
    Counter { limit: SignalValue, wrap: bool, init: SignalValue },
    Relay { on: SignalValue, off: SignalValue, on_value: SignalValue, off_value: SignalValue, init_on: bool },
    RateLimiter { rise: SignalValue, fall: SignalValue, init: SignalValue },
    Integrator { gain: SignalValue, lower: SignalValue, upper: SignalValue, init: SignalValue },
    LowPass { alpha: SignalValue, init: SignalValue },
    ConditionalHold { init: SignalValue },
    Pid { kp: SignalValue, ki: SignalValue, kd: SignalValue, lower: SignalValue, upper: SignalValue },
    Lookup1d { x: Vec<SignalValue>, y: Vec<SignalValue> },
}

/// Validation error: (diagnostic code, message).
pub type LibError = (&'static str, String);

fn type_err(msg: impl Into<String>) -> LibError { ("E008", msg.into()) }
fn param_err(msg: impl Into<String>) -> LibError { ("E006", msg.into()) }

// ── Parameter helpers ────────────────────────────────────────────────────────

fn param<'a>(b: &'a Block, name: &str, default: &'a serde_json::Value) -> &'a serde_json::Value {
    b.parameters.get(name).unwrap_or(default)
}

fn value(b: &Block, name: &str, ty: ScalarType, default: serde_json::Value) -> Result<SignalValue, LibError> {
    SignalValue::from_json(param(b, name, &default), &ty).map_err(|e| param_err(format!("'{name}': {e}")))
}

fn flag(b: &Block, name: &str, default: bool) -> Result<bool, LibError> {
    match b.parameters.get(name) {
        None => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| param_err(format!("'{name}' must be true or false"))),
    }
}

fn choice<'a>(b: &'a Block, name: &str, default: &'a str, allowed: &[&str]) -> Result<&'a str, LibError> {
    let s = match b.parameters.get(name) {
        None => default,
        Some(v) => v.as_str().ok_or_else(|| param_err(format!("'{name}' must be a string")))?,
    };
    if allowed.contains(&s) { Ok(s) } else { Err(param_err(format!("'{name}' must be one of {allowed:?}, got {s:?}"))) }
}

fn values(b: &Block, name: &str, ty: ScalarType) -> Result<Vec<SignalValue>, LibError> {
    let arr = b.parameters.get(name).and_then(|v| v.as_array())
        .ok_or_else(|| param_err(format!("'{name}' must be an array of numbers")))?;
    arr.iter().map(|v| SignalValue::from_json(v, &ty).map_err(|e| param_err(format!("'{name}': {e}")))).collect()
}

fn cmp(a: &SignalValue, b: &SignalValue) -> Option<Ordering> { a.partial_cmp_same(b) }
fn le(a: &SignalValue, b: &SignalValue) -> bool { matches!(cmp(a, b), Some(Less | Equal)) }

// ── Library lookup ───────────────────────────────────────────────────────────

/// `true` for kinds implemented by this module.
pub fn is_library_kind(kind: &BlockKind) -> bool {
    !matches!(
        kind,
        BlockKind::Inport | BlockKind::Outport | BlockKind::Constant | BlockKind::Parameter
            | BlockKind::Add | BlockKind::Subtract | BlockKind::Saturation | BlockKind::Cast
            | BlockKind::BoolAnd | BlockKind::BoolOr | BlockKind::BoolNot | BlockKind::Compare
            | BlockKind::Switch | BlockKind::BitwiseAnd | BlockKind::UnitDelay | BlockKind::Probe
            | BlockKind::Terminator
    )
}

/// `true` if the block carries state between ticks (Unit Delay or a
/// stateful library block).
pub fn is_stateful_block(b: &Block) -> bool {
    b.kind == BlockKind::UnitDelay || matches!(lib_op(b), Some(Ok(op)) if !op.init_state().is_empty())
}

/// Parse and type-check a library block. `None` if `b` is not a library kind.
pub fn lib_op(b: &Block) -> Option<Result<LibOp, LibError>> {
    is_library_kind(&b.kind).then(|| build(b))
}

fn build(b: &Block) -> Result<LibOp, LibError> {
    use serde_json::json;
    let ins: Vec<ScalarType> = b.ports.iter().filter(|p| p.direction == PortDirection::In).map(|p| p.signal_type).collect();
    let out = b.ports.iter().find(|p| p.direction == PortDirection::Out)
        .map(|p| p.signal_type)
        .ok_or_else(|| param_err(format!("{:?} block has no output port", b.kind)))?;
    let kind = format!("{:?}", b.kind);

    // Port count and feedthrough must match the library definition: the
    // scheduler trusts the declared feedthrough flags.
    let (n_in, dft) = arity(&b.kind);
    if ins.len() != n_in {
        return Err(param_err(format!("{kind} block needs {n_in} input port(s), has {}", ins.len())));
    }
    if let Some(p) = b.ports.iter().find(|p| p.direction == PortDirection::In && p.direct_feedthrough != dft) {
        return Err(type_err(format!("{kind} input '{}' must have direct_feedthrough = {dft}", p.name)));
    }

    // Type rules.
    let t = out;
    let same = |allowed: fn(ScalarType) -> bool, what: &str| -> Result<(), LibError> {
        if let Some(bad) = ins.iter().find(|&&x| x != t) {
            return Err(type_err(format!("{kind} ports must share one type: input is {} but output is {}", bad.c_name(), t.c_name())));
        }
        if allowed(t) { Ok(()) } else { Err(type_err(format!("{kind} ports must be {what}, got {}", t.c_name()))) }
    };
    let signed = |x: ScalarType| x.is_float() || x.int_range().is_some_and(|r| r.0 < 0);
    let numeric = |x: ScalarType| x.is_numeric();
    let int = |x: ScalarType| x.is_int();
    let float = |x: ScalarType| x.is_float();
    let bool_ = |x: ScalarType| x == ScalarType::Bool;

    let op = match b.kind {
        BlockKind::Ground => LibOp::Ground,
        BlockKind::Product => { same(numeric, "numeric")?; LibOp::Product }
        BlockKind::Divide => { same(numeric, "numeric")?; LibOp::Divide }
        BlockKind::Gain => { same(numeric, "numeric")?; LibOp::Gain(value(b, "gain", t, json!(1))?) }
        BlockKind::UnaryMinus => { same(signed, "signed integer or float")?; LibOp::UnaryMinus }
        BlockKind::Abs => { same(signed, "signed integer or float")?; LibOp::Abs }
        BlockKind::Sign => { same(signed, "signed integer or float")?; LibOp::Sign }
        BlockKind::MinMax => {
            same(numeric, "numeric")?;
            LibOp::MinMax { max: choice(b, "op", "min", &["min", "max"])? == "max" }
        }
        BlockKind::DeadZone => {
            same(numeric, "numeric")?;
            let start = value(b, "start", t, json!(-1))?;
            let end = value(b, "end", t, json!(1))?;
            let zero = SignalValue::default_for(&t);
            if !(le(&start, &zero) && le(&zero, &end)) {
                return Err(param_err(format!("DeadZone needs start ≤ 0 ≤ end, got [{start}, {end}]")));
            }
            LibOp::DeadZone { start, end }
        }
        BlockKind::Modulo => {
            same(int, "integer")?;
            LibOp::Modulo { modulo: choice(b, "op", "rem", &["rem", "mod"])? == "mod" }
        }
        BlockKind::SaturationDynamic => { same(numeric, "numeric")?; LibOp::SaturationDynamic }
        BlockKind::Rounding => {
            same(float, "float")?;
            LibOp::Rounding(match choice(b, "op", "round", &["floor", "ceil", "round", "fix"])? {
                "floor" => RoundMode::Floor,
                "ceil" => RoundMode::Ceil,
                "fix" => RoundMode::Fix,
                _ => RoundMode::Round,
            })
        }
        BlockKind::Logical => {
            same(bool_, "bool")?;
            LibOp::Logical(match choice(b, "op", "and", &["and", "or", "xor", "nand", "nor", "xnor"])? {
                "or" => LogicOp::Or,
                "xor" => LogicOp::Xor,
                "nand" => LogicOp::Nand,
                "nor" => LogicOp::Nor,
                "xnor" => LogicOp::Xnor,
                _ => LogicOp::And,
            })
        }
        BlockKind::Bitwise => {
            same(int, "integer")?;
            LibOp::Bitwise(match choice(b, "op", "and", &["and", "or", "xor", "nand", "nor"])? {
                "or" => BitOp::Or,
                "xor" => BitOp::Xor,
                "nand" => BitOp::Nand,
                "nor" => BitOp::Nor,
                _ => BitOp::And,
            })
        }
        BlockKind::BitNot => { same(int, "integer")?; LibOp::BitNot }
        BlockKind::Shift => {
            same(int, "integer")?;
            let left = choice(b, "direction", "right", &["left", "right"])? == "left";
            let width = t.size_bytes() as u64 * 8;
            let n = param(b, "count", &json!(1)).as_u64().filter(|&n| n < width)
                .ok_or_else(|| param_err(format!("'count' must be an integer in [0, {}]", width - 1)))? as u32;
            if left && signed(t) {
                return Err(type_err("Shift left needs an unsigned type (signed left overflow is undefined in C)"));
            }
            LibOp::Shift { left, n }
        }
        BlockKind::Interval => {
            if out != ScalarType::Bool || !ins[0].is_numeric() {
                return Err(type_err("Interval needs a numeric input and a bool output"));
            }
            let ty = ins[0];
            let lower = value(b, "lower", ty, json!(0))?;
            let upper = value(b, "upper", ty, json!(1))?;
            if !le(&lower, &upper) {
                return Err(param_err(format!("Interval: lower ({lower}) > upper ({upper})")));
            }
            LibOp::Interval {
                lower, upper,
                lower_closed: flag(b, "lower_closed", true)?,
                upper_closed: flag(b, "upper_closed", true)?,
            }
        }
        BlockKind::Delay => {
            same(|_| true, "")?;
            let n = param(b, "length", &json!(2)).as_u64().filter(|n| (1..=MAX_TABLE as u64).contains(n))
                .ok_or_else(|| param_err(format!("'length' must be an integer in [1, {MAX_TABLE}]")))? as usize;
            let iv = value(b, "initial_value", t, if t == ScalarType::Bool { json!(false) } else { json!(0) })?;
            LibOp::Delay { init: vec![iv; n] }
        }
        BlockKind::Detect => {
            if out != ScalarType::Bool {
                return Err(type_err("Detect output must be bool"));
            }
            let ty = ins[0];
            LibOp::Detect {
                mode: match choice(b, "mode", "change", &["change", "increase", "decrease"])? {
                    "increase" => DetectMode::Increase,
                    "decrease" => DetectMode::Decrease,
                    _ => DetectMode::Change,
                },
                init: value(b, "initial_value", ty, if ty == ScalarType::Bool { json!(false) } else { json!(0) })?,
            }
        }
        BlockKind::Counter => {
            if !ins.iter().all(|&x| x == ScalarType::Bool) || !out.is_int() {
                return Err(type_err("Counter needs bool inc/reset inputs and an integer output"));
            }
            let limit = value(b, "limit", t, json!(10))?;
            let init = value(b, "initial_value", t, json!(0))?;
            let zero = SignalValue::default_for(&t);
            if !(le(&zero, &init) && le(&init, &limit)) {
                return Err(param_err(format!("Counter needs 0 ≤ initial_value ≤ limit, got {init} / {limit}")));
            }
            LibOp::Counter { limit, init, wrap: choice(b, "on_limit", "wrap", &["wrap", "saturate"])? == "wrap" }
        }
        BlockKind::Relay => {
            same(numeric, "numeric")?;
            let on = value(b, "on_point", t, json!(1))?;
            let off = value(b, "off_point", t, json!(0))?;
            if !le(&off, &on) {
                return Err(param_err(format!("Relay needs off_point ≤ on_point, got {off} > {on}")));
            }
            LibOp::Relay {
                on, off,
                on_value: value(b, "on_value", t, json!(1))?,
                off_value: value(b, "off_value", t, json!(0))?,
                init_on: flag(b, "initial_on", false)?,
            }
        }
        BlockKind::RateLimiter => {
            same(float, "float")?;
            let rise = value(b, "rising", t, json!(1))?;
            let fall = value(b, "falling", t, json!(-1))?;
            let zero = SignalValue::default_for(&t);
            if !(le(&zero, &rise) && le(&fall, &zero)) {
                return Err(param_err("RateLimiter needs rising ≥ 0 and falling ≤ 0 (per tick)"));
            }
            LibOp::RateLimiter { rise, fall, init: value(b, "initial_value", t, json!(0))? }
        }
        BlockKind::DiscreteIntegrator => {
            same(float, "float")?;
            let lower = value(b, "lower", t, json!(-1e6))?;
            let upper = value(b, "upper", t, json!(1e6))?;
            let init = value(b, "initial_value", t, json!(0))?;
            if !(le(&lower, &init) && le(&init, &upper)) {
                return Err(param_err(format!("DiscreteIntegrator needs lower ≤ initial_value ≤ upper")));
            }
            LibOp::Integrator { gain: value(b, "gain", t, json!(1))?, lower, upper, init }
        }
        BlockKind::LowPass => {
            same(float, "float")?;
            let alpha = value(b, "alpha", t, json!(0.5))?;
            if !(alpha.as_f64() > 0.0 && alpha.as_f64() <= 1.0) {
                return Err(param_err(format!("LowPass needs 0 < alpha ≤ 1, got {alpha}")));
            }
            LibOp::LowPass { alpha, init: value(b, "initial_value", t, json!(0))? }
        }
        BlockKind::ConditionalHold => {
            if ins[0] != out || ins[1] != ScalarType::Bool {
                return Err(type_err("ConditionalHold needs inputs (u: T, hold: bool) and output T"));
            }
            LibOp::ConditionalHold {
                init: value(b, "initial_value", t, if t == ScalarType::Bool { json!(false) } else { json!(0) })?,
            }
        }
        BlockKind::Pid => {
            same(float, "float")?;
            let lower = value(b, "lower", t, json!(-1e6))?;
            let upper = value(b, "upper", t, json!(1e6))?;
            if !le(&lower, &upper) {
                return Err(param_err("PID needs lower ≤ upper"));
            }
            LibOp::Pid {
                kp: value(b, "kp", t, json!(1))?,
                ki: value(b, "ki", t, json!(0))?,
                kd: value(b, "kd", t, json!(0))?,
                lower, upper,
            }
        }
        BlockKind::Lookup1d => {
            same(float, "float")?;
            let x = values(b, "breakpoints", t)?;
            let y = values(b, "table", t)?;
            if x.len() < 2 || x.len() > MAX_TABLE || x.len() != y.len() {
                return Err(param_err(format!("Lookup1d needs 2–{MAX_TABLE} breakpoints and an equal-length table")));
            }
            if x.windows(2).any(|w| cmp(&w[0], &w[1]) != Some(Less)) {
                return Err(param_err("Lookup1d breakpoints must be strictly increasing"));
            }
            LibOp::Lookup1d { x, y }
        }
        _ => unreachable!("not a library kind: {kind}"),
    };
    Ok(op)
}

/// (input count, input direct feedthrough) per library kind.
fn arity(kind: &BlockKind) -> (usize, bool) {
    match kind {
        BlockKind::Ground => (0, true),
        BlockKind::Product | BlockKind::Divide | BlockKind::MinMax | BlockKind::Modulo
        | BlockKind::Logical | BlockKind::Bitwise | BlockKind::Counter | BlockKind::ConditionalHold => (2, true),
        BlockKind::SaturationDynamic => (3, true),
        BlockKind::Delay | BlockKind::DiscreteIntegrator => (1, false),
        _ => (1, true),
    }
}

// ── Typed arithmetic helpers (MIL side) ─────────────────────────────────────

fn i(v: &SignalValue) -> i128 { v.as_i128().unwrap() }
fn sat(v: i128, ty: ScalarType) -> SignalValue { SignalValue::from_i128_saturating(v, ty) }
fn bool_of(v: &SignalValue) -> bool { v.as_bool() }

/// Apply a float op in the operands' own precision, or an integer op on i128.
fn num2(a: &SignalValue, b: &SignalValue, int: impl Fn(i128, i128) -> i128, f32op: fn(f32, f32) -> f32, f64op: fn(f64, f64) -> f64) -> SignalValue {
    match (*a, *b) {
        (SignalValue::F32(x), SignalValue::F32(y)) => SignalValue::F32(f32op(x, y)),
        (SignalValue::F64(x), SignalValue::F64(y)) => SignalValue::F64(f64op(x, y)),
        _ => sat(int(i(a), i(b)), a.signal_type()),
    }
}

fn mul(a: &SignalValue, b: &SignalValue) -> SignalValue { num2(a, b, |x, y| x.saturating_mul(y), |x, y| x * y, |x, y| x * y) }
fn add(a: &SignalValue, b: &SignalValue) -> SignalValue { SignalValue::add_saturate(a, b) }
fn sub(a: &SignalValue, b: &SignalValue) -> SignalValue { SignalValue::sub_saturate(a, b) }

fn div(a: &SignalValue, b: &SignalValue) -> SignalValue {
    num2(a, b, |x, y| match (x, y) {
        (0, 0) => 0,
        (x, 0) => if x > 0 { i128::MAX } else { i128::MIN },
        (x, y) => x / y, // i128 holds MIN/-1; `sat` clamps it to MAX
    }, |x, y| x / y, |x, y| x / y)
}

fn neg(a: &SignalValue) -> SignalValue {
    match *a {
        SignalValue::F32(x) => SignalValue::F32(-x),
        SignalValue::F64(x) => SignalValue::F64(-x),
        _ => sat(-i(a), a.signal_type()),
    }
}

fn lit_like(a: &SignalValue, n: i32) -> SignalValue {
    match a.signal_type() {
        ScalarType::F32 => SignalValue::F32(n as f32),
        ScalarType::F64 => SignalValue::F64(n as f64),
        ScalarType::Bool => SignalValue::Bool(n != 0),
        t => sat(n as i128, t),
    }
}

/// Two's-complement bit pattern of an integer value, zero-extended to u64.
fn to_bits(v: &SignalValue) -> u64 {
    let w = v.signal_type().size_bytes() * 8;
    let mask = if w == 64 { u64::MAX } else { (1u64 << w) - 1 };
    (i(v) as u64) & mask
}

fn from_bits(bits: u64, ty: ScalarType) -> SignalValue {
    let w = ty.size_bytes() * 8;
    let mask = if w == 64 { u64::MAX } else { (1u64 << w) - 1 };
    let b = bits & mask;
    let signed = ty.int_range().unwrap().0 < 0;
    let v = if signed && (b >> (w - 1)) & 1 == 1 { b as i128 - (1i128 << w) } else { b as i128 };
    sat(v, ty)
}

/// Truncate toward zero without libm: exact because |x| ≥ 2^mant is integral.
fn fix(v: &SignalValue) -> SignalValue {
    match *v {
        SignalValue::F32(x) => SignalValue::F32(if x < 8388608.0 && x > -8388608.0 { (x as i32) as f32 } else { x }),
        SignalValue::F64(x) => SignalValue::F64(if x < 4503599627370496.0 && x > -4503599627370496.0 { (x as i64) as f64 } else { x }),
        _ => unreachable!(),
    }
}

fn gt(a: &SignalValue, b: &SignalValue) -> bool { cmp(a, b) == Some(Greater) }
fn lt(a: &SignalValue, b: &SignalValue) -> bool { cmp(a, b) == Some(Less) }
fn ge(a: &SignalValue, b: &SignalValue) -> bool { matches!(cmp(a, b), Some(Greater | Equal)) }

impl LibOp {
    /// `false` when the output depends only on state (inputs break cycles).
    pub fn feedthrough(&self) -> bool {
        !matches!(self, LibOp::Delay { .. } | LibOp::Integrator { .. })
    }

    /// Initial state slots (empty for stateless blocks).
    pub fn init_state(&self) -> Vec<SignalValue> {
        match self {
            LibOp::Delay { init } => init.clone(),
            LibOp::Detect { init, .. } | LibOp::Counter { init, .. } | LibOp::RateLimiter { init, .. }
            | LibOp::Integrator { init, .. } | LibOp::LowPass { init, .. } | LibOp::ConditionalHold { init } => vec![*init],
            LibOp::Relay { init_on, .. } => vec![SignalValue::Bool(*init_on)],
            LibOp::Pid { kp, .. } => vec![SignalValue::default_for(&kp.signal_type()); 2],
            _ => Vec::new(),
        }
    }

    fn relay_on(&self, u: &SignalValue, s: &SignalValue) -> bool {
        let LibOp::Relay { on, off, .. } = self else { unreachable!() };
        if ge(u, on) { true } else if le(u, off) { false } else { bool_of(s) }
    }

    /// PID raw (unclamped) output: `(kp*e + i) + kd*(e - e_prev)`.
    fn pid_raw(&self, e: &SignalValue, s: &[SignalValue]) -> SignalValue {
        let LibOp::Pid { kp, kd, .. } = self else { unreachable!() };
        add(&add(&mul(kp, e), &s[0]), &mul(kd, &sub(e, &s[1])))
    }

    /// Reference output for one tick. `u` is empty for non-feedthrough ops.
    pub fn eval(&self, out: ScalarType, u: &[SignalValue], s: &[SignalValue]) -> SignalValue {
        match self {
            LibOp::Ground => SignalValue::default_for(&out),
            LibOp::Product => mul(&u[0], &u[1]),
            LibOp::Divide => div(&u[0], &u[1]),
            LibOp::Gain(k) => mul(&u[0], k),
            LibOp::UnaryMinus => neg(&u[0]),
            LibOp::Abs => if lt(&u[0], &lit_like(&u[0], 0)) { neg(&u[0]) } else { u[0] },
            LibOp::Sign => {
                let z = lit_like(&u[0], 0);
                if gt(&u[0], &z) { lit_like(&u[0], 1) } else if lt(&u[0], &z) { lit_like(&u[0], -1) } else { u[0] }
            }
            LibOp::MinMax { max } => {
                let pick_b = if *max { gt(&u[1], &u[0]) } else { lt(&u[1], &u[0]) };
                if pick_b { u[1] } else { u[0] }
            }
            LibOp::DeadZone { start, end } => {
                if gt(&u[0], end) { sub(&u[0], end) } else if lt(&u[0], start) { sub(&u[0], start) } else { SignalValue::default_for(&out) }
            }
            LibOp::Modulo { modulo } => {
                let (a, b) = (i(&u[0]), i(&u[1]));
                let r = if b == 0 { a } else if b == -1 { 0 } else { a % b };
                let r = if *modulo && r != 0 && ((r < 0) != (b < 0)) { r + b } else { r };
                sat(r, out)
            }
            LibOp::SaturationDynamic => SignalValue::saturate(&u[0], &u[1], &u[2]),
            LibOp::Rounding(mode) => {
                let x = &u[0];
                let t = fix(x);
                let one = lit_like(x, 1);
                match mode {
                    RoundMode::Fix => t,
                    RoundMode::Floor => if gt(&t, x) { sub(&t, &one) } else { t },
                    RoundMode::Ceil => if lt(&t, x) { add(&t, &one) } else { t },
                    RoundMode::Round => {
                        let d = sub(x, &t);
                        let half = match x { SignalValue::F32(_) => SignalValue::F32(0.5), _ => SignalValue::F64(0.5) };
                        let mhalf = neg(&half);
                        if ge(&d, &half) { add(&t, &one) } else if le(&d, &mhalf) { sub(&t, &one) } else { t }
                    }
                }
            }
            LibOp::Logical(op) => {
                let (a, b) = (bool_of(&u[0]), bool_of(&u[1]));
                SignalValue::Bool(match op {
                    LogicOp::And => a && b,
                    LogicOp::Or => a || b,
                    LogicOp::Xor => a != b,
                    LogicOp::Nand => !(a && b),
                    LogicOp::Nor => !(a || b),
                    LogicOp::Xnor => a == b,
                })
            }
            LibOp::Bitwise(op) => {
                let (a, b) = (to_bits(&u[0]), to_bits(&u[1]));
                from_bits(match op {
                    BitOp::And => a & b,
                    BitOp::Or => a | b,
                    BitOp::Xor => a ^ b,
                    BitOp::Nand => !(a & b),
                    BitOp::Nor => !(a | b),
                }, out)
            }
            LibOp::BitNot => from_bits(!to_bits(&u[0]), out),
            LibOp::Shift { left, n } => {
                if *left { from_bits(to_bits(&u[0]) << n, out) } else { sat(i(&u[0]) >> n, out) }
            }
            LibOp::Interval { lower, upper, lower_closed, upper_closed } => {
                let x = &u[0];
                let lo_ok = if *lower_closed { ge(x, lower) } else { gt(x, lower) };
                let hi_ok = if *upper_closed { le(x, upper) } else { lt(x, upper) };
                SignalValue::Bool(lo_ok && hi_ok)
            }
            LibOp::Delay { .. } | LibOp::Integrator { .. } => s[0],
            LibOp::Detect { mode, .. } => SignalValue::Bool(match mode {
                DetectMode::Change => cmp(&u[0], &s[0]) != Some(Equal),
                DetectMode::Increase => gt(&u[0], &s[0]),
                DetectMode::Decrease => lt(&u[0], &s[0]),
            }),
            LibOp::Counter { limit, wrap, init } => {
                let c = s[0];
                if bool_of(&u[1]) {
                    *init
                } else if bool_of(&u[0]) {
                    if ge(&c, limit) { if *wrap { SignalValue::default_for(&out) } else { *limit } } else { sat(i(&c) + 1, out) }
                } else {
                    c
                }
            }
            LibOp::Relay { on_value, off_value, .. } => if self.relay_on(&u[0], &s[0]) { *on_value } else { *off_value },
            LibOp::RateLimiter { rise, fall, .. } => {
                let d = sub(&u[0], &s[0]);
                if gt(&d, rise) { add(&s[0], rise) } else if lt(&d, fall) { add(&s[0], fall) } else { u[0] }
            }
            LibOp::LowPass { alpha, .. } => add(&s[0], &mul(alpha, &sub(&u[0], &s[0]))),
            LibOp::ConditionalHold { .. } => if bool_of(&u[1]) { s[0] } else { u[0] },
            LibOp::Pid { lower, upper, .. } => SignalValue::saturate(&self.pid_raw(&u[0], s), lower, upper),
            LibOp::Lookup1d { x, y } => {
                let v = &u[0];
                let n = x.len();
                if !gt(v, &x[0]) {
                    y[0]
                } else if ge(v, &x[n - 1]) {
                    y[n - 1]
                } else {
                    let k = (0..n - 2).find(|&k| lt(v, &x[k + 1])).unwrap_or(n - 2);
                    let slope = div(&sub(&y[k + 1], &y[k]), &sub(&x[k + 1], &x[k]));
                    add(&y[k], &mul(&sub(v, &x[k]), &slope))
                }
            }
        }
    }

    /// State after this tick, given all inputs, the old state and the output.
    pub fn next_state(&self, u: &[SignalValue], s: &[SignalValue], y: SignalValue) -> Vec<SignalValue> {
        match self {
            LibOp::Delay { .. } => s[1..].iter().copied().chain([u[0]]).collect(),
            LibOp::Detect { .. } => vec![u[0]],
            LibOp::Counter { .. } | LibOp::RateLimiter { .. } | LibOp::LowPass { .. } | LibOp::ConditionalHold { .. } => vec![y],
            LibOp::Relay { .. } => vec![SignalValue::Bool(self.relay_on(&u[0], &s[0]))],
            LibOp::Integrator { gain, lower, upper, .. } => {
                vec![SignalValue::saturate(&add(&s[0], &mul(gain, &u[0])), lower, upper)]
            }
            LibOp::Pid { ki, lower, upper, .. } => {
                let raw = self.pid_raw(&u[0], s);
                let kie = mul(ki, &u[0]);
                let z = lit_like(&kie, 0);
                let windup = (gt(&raw, upper) && gt(&kie, &z)) || (lt(&raw, lower) && lt(&kie, &z));
                vec![if windup { s[0] } else { add(&s[0], &kie) }, u[0]]
            }
            _ => Vec::new(),
        }
    }

    // ── C lowering ───────────────────────────────────────────────────────────

    /// C for the output: local declarations (may use names starting with
    /// `tmp`) and the output expression. `u` is empty for non-feedthrough ops;
    /// `s` are the state slot lvalues. All names are side-effect free.
    pub fn emit(&self, out: ScalarType, u: &[String], s: &[String], tmp: &str) -> (Vec<String>, String) {
        let t = out.c_name();
        let mut decls = Vec::new();
        let lit = |v: &SignalValue| c_literal(v);
        let expr = match self {
            LibOp::Ground => lit(&SignalValue::default_for(&out)),
            LibOp::Product => emit_mul(out, &u[0], &u[1]),
            LibOp::Gain(k) => emit_mul(out, &u[0], &lit(k)),
            LibOp::Divide => {
                let (a, b) = (&u[0], &u[1]);
                if out.is_float() {
                    format!("({a} / {b})")
                } else {
                    let zero = lit(&SignalValue::default_for(&out));
                    let max = int_max_macro(out);
                    match int_min_macro(out) {
                        Some(min) => format!(
                            "({b} == 0) ? (({a} == 0) ? {zero} : ({a} > 0) ? {max} : {min}) \
                             : ({a} == {min} && {b} == -1) ? {max} : ({t})({a} / {b})"
                        ),
                        None => format!("({b} == 0) ? (({a} == 0) ? {zero} : {max}) : ({t})({a} / {b})"),
                    }
                }
            }
            LibOp::UnaryMinus => match int_min_macro(out) {
                Some(min) => format!("({a} == {min}) ? {max} : ({t})(-{a})", a = u[0], max = int_max_macro(out)),
                None => format!("(-{})", u[0]),
            },
            LibOp::Abs => match int_min_macro(out) {
                Some(min) => format!("({a} == {min}) ? {max} : ({a} < 0) ? ({t})(-{a}) : {a}", a = u[0], max = int_max_macro(out)),
                None => format!("(({a} < 0) ? -{a} : {a})", a = u[0]),
            },
            LibOp::Sign => format!("(({a} > 0) ? ({t})1 : ({a} < 0) ? ({t})-1 : {a})", a = u[0]),
            LibOp::MinMax { max } => {
                let op = if *max { '>' } else { '<' };
                format!("(({b} {op} {a}) ? {b} : {a})", a = u[0], b = u[1])
            }
            LibOp::DeadZone { start, end } => format!(
                "{} ? ({t})({u} - {e}) : {} ? ({t})({u} - {s}) : {zero}",
                cmp_lit(&u[0], ">", end), cmp_lit(&u[0], "<", start),
                u = u[0], e = lit(end), s = lit(start), zero = lit(&SignalValue::default_for(&out))
            ),
            LibOp::Modulo { modulo } => {
                let (a, b) = (&u[0], &u[1]);
                let signed = int_min_macro(out).is_some();
                let rem = if signed {
                    format!("({b} == 0) ? {a} : ({b} == -1) ? ({t})0 : ({t})({a} % {b})")
                } else {
                    format!("({b} == 0) ? {a} : ({t})({a} % {b})")
                };
                if *modulo && signed {
                    decls.push(format!("{t} {tmp} = {rem};"));
                    format!("({tmp} != 0 && (({tmp} < 0) != ({b} < 0))) ? ({t})({tmp} + {b}) : {tmp}")
                } else {
                    rem
                }
            }
            LibOp::SaturationDynamic => format!("({x} < {lo}) ? {lo} : ({x} > {hi}) ? {hi} : {x}", x = u[0], lo = u[1], hi = u[2]),
            LibOp::Rounding(mode) => {
                let (x, bound, it) = (&u[0], if out == ScalarType::F32 { "8388608.0f" } else { "4503599627370496.0" },
                    if out == ScalarType::F32 { "int32_t" } else { "int64_t" });
                decls.push(format!("{t} {tmp} = ({x} < {bound} && {x} > -{bound}) ? ({t})({it}){x} : {x};"));
                let one = lit(&lit_like(&SignalValue::default_for(&out), 1));
                let half = if out == ScalarType::F32 { "0.5f" } else { "0.5" };
                match mode {
                    RoundMode::Fix => tmp.to_string(),
                    RoundMode::Floor => format!("({tmp} > {x}) ? ({tmp} - {one}) : {tmp}"),
                    RoundMode::Ceil => format!("({tmp} < {x}) ? ({tmp} + {one}) : {tmp}"),
                    RoundMode::Round => format!(
                        "(({x} - {tmp}) >= {half}) ? ({tmp} + {one}) : (({x} - {tmp}) <= -{half}) ? ({tmp} - {one}) : {tmp}"
                    ),
                }
            }
            LibOp::Logical(op) => {
                let (a, b) = (&u[0], &u[1]);
                match op {
                    LogicOp::And => format!("({a} && {b})"),
                    LogicOp::Or => format!("({a} || {b})"),
                    LogicOp::Xor => format!("({a} != {b})"),
                    LogicOp::Nand => format!("(!({a} && {b}))"),
                    LogicOp::Nor => format!("(!({a} || {b}))"),
                    LogicOp::Xnor => format!("({a} == {b})"),
                }
            }
            LibOp::Bitwise(op) => {
                let (a, b) = (&u[0], &u[1]);
                match op {
                    BitOp::And => format!("({t})({a} & {b})"),
                    BitOp::Or => format!("({t})({a} | {b})"),
                    BitOp::Xor => format!("({t})({a} ^ {b})"),
                    BitOp::Nand => format!("({t})~({a} & {b})"),
                    BitOp::Nor => format!("({t})~({a} | {b})"),
                }
            }
            LibOp::BitNot => format!("({t})~{}", u[0]),
            LibOp::Shift { left, n } => {
                let a = &u[0];
                if *left {
                    format!("({t})({a} << {n}U)")
                } else if int_min_macro(out).is_some() {
                    format!("({a} < 0) ? ({t})~(~{a} >> {n}U) : ({t})({a} >> {n}U)")
                } else {
                    format!("({t})({a} >> {n}U)")
                }
            }
            LibOp::Interval { lower, upper, lower_closed, upper_closed } => format!(
                "({} && {})",
                cmp_lit(&u[0], if *lower_closed { ">=" } else { ">" }, lower),
                cmp_lit(&u[0], if *upper_closed { "<=" } else { "<" }, upper)
            ),
            LibOp::Delay { .. } | LibOp::Integrator { .. } => s[0].clone(),
            LibOp::Detect { mode, .. } => {
                let op = match mode { DetectMode::Change => "!=", DetectMode::Increase => ">", DetectMode::Decrease => "<" };
                format!("({} {op} {})", u[0], s[0])
            }
            LibOp::Counter { limit, wrap, init } => format!(
                "({r}) ? {init} : ({inc}) ? ({at} ? {top} : ({t})({c} + 1)) : {c}",
                r = u[1], inc = u[0], c = s[0], init = lit(init),
                at = cmp_lit(&s[0], ">=", limit),
                top = if *wrap { lit(&SignalValue::default_for(&out)) } else { lit(limit) }
            ),
            LibOp::Relay { on, off, on_value, off_value, .. } => {
                decls.push(format!(
                    "bool {tmp} = {} ? true : {} ? false : {};",
                    cmp_lit(&u[0], ">=", on), cmp_lit(&u[0], "<=", off), s[0]
                ));
                format!("{tmp} ? {} : {}", lit(on_value), lit(off_value))
            }
            LibOp::RateLimiter { rise, fall, .. } => {
                decls.push(format!("{t} {tmp} = ({} - {});", u[0], s[0]));
                format!(
                    "({tmp} > {r}) ? ({t})({s} + {r}) : ({tmp} < {f}) ? ({t})({s} + {f}) : {u}",
                    r = lit(rise), f = lit(fall), s = s[0], u = u[0]
                )
            }
            LibOp::LowPass { alpha, .. } => format!("({s} + {a} * ({u} - {s}))", s = s[0], a = lit(alpha), u = u[0]),
            LibOp::ConditionalHold { .. } => format!("({} ? {} : {})", u[1], s[0], u[0]),
            LibOp::Pid { kp, kd, lower, upper, .. } => {
                decls.push(format!(
                    "{t} {tmp} = (({kp} * {e}) + {i}) + ({kd} * ({e} - {ep}));",
                    kp = lit(kp), kd = lit(kd), e = u[0], i = s[0], ep = s[1]
                ));
                format!("({tmp} < {lo}) ? {lo} : ({tmp} > {hi}) ? {hi} : {tmp}", lo = lit(lower), hi = lit(upper))
            }
            LibOp::Lookup1d { x, y } => {
                let v = &u[0];
                let n = x.len();
                let seg = |k: usize| format!(
                    "({yk} + (({v} - {xk}) * (({yk1} - {yk}) / ({xk1} - {xk}))))",
                    yk = lit(&y[k]), yk1 = lit(&y[k + 1]), xk = lit(&x[k]), xk1 = lit(&x[k + 1])
                );
                let mut e = format!("(!({v} > {})) ? {} : ({v} >= {}) ? {} : ", lit(&x[0]), lit(&y[0]), lit(&x[n - 1]), lit(&y[n - 1]));
                for k in 0..n - 2 {
                    e.push_str(&format!("({v} < {}) ? {} : ", lit(&x[k + 1]), seg(k)));
                }
                e.push_str(&seg(n - 2));
                e
            }
        };
        (decls, expr)
    }

    /// C right-hand sides for each state slot, assigned in slot order after
    /// the tick (`y` is the output local, `tmp` the name passed to `emit`).
    /// Slot k's expression never reads an already-updated slot j < k.
    pub fn emit_next(&self, out: ScalarType, u: &[String], s: &[String], y: &str, tmp: &str) -> Vec<String> {
        let t = out.c_name();
        match self {
            LibOp::Delay { .. } => s[1..].iter().cloned().chain([u[0].clone()]).collect(),
            LibOp::Detect { .. } => vec![u[0].clone()],
            LibOp::Counter { .. } | LibOp::RateLimiter { .. } | LibOp::LowPass { .. } | LibOp::ConditionalHold { .. } => vec![y.to_string()],
            LibOp::Relay { .. } => vec![tmp.to_string()],
            LibOp::Integrator { gain, lower, upper, .. } => {
                let v = format!("({} + {} * {})", s[0], c_literal(gain), u[0]);
                vec![format!("({v} < {lo}) ? {lo} : ({v} > {hi}) ? {hi} : ({t}){v}", lo = c_literal(lower), hi = c_literal(upper))]
            }
            LibOp::Pid { ki, lower, upper, .. } => {
                let kie = format!("({} * {})", c_literal(ki), u[0]);
                vec![
                    format!(
                        "(({tmp} > {hi} && {kie} > 0) || ({tmp} < {lo} && {kie} < 0)) ? {i} : ({t})({i} + {kie})",
                        hi = c_literal(upper), lo = c_literal(lower), i = s[0]
                    ),
                    u[0].clone(),
                ]
            }
            _ => Vec::new(),
        }
    }
}

/// `var op v` in C, folding comparisons that are vacuous at an integer type's
/// limit (`-Wtype-limits` rejects e.g. `u >= 0` on unsigned types).
fn cmp_lit(var: &str, op: &str, v: &SignalValue) -> String {
    if let (Some((lo, hi)), Some(n)) = (v.signal_type().int_range(), v.as_i128()) {
        match op {
            // `(void)var` keeps the operand used when every test folds away.
            ">=" if n == lo => return format!("((void){var}, 1)"),
            "<=" if n == hi => return format!("((void){var}, 1)"),
            "<" if n == lo => return format!("((void){var}, 0)"),
            ">" if n == hi => return format!("((void){var}, 0)"),
            _ => {}
        }
    }
    format!("({var} {op} {})", c_literal(v))
}

/// Saturating (integer) or IEEE (float) `a * b` in type `ty`.
fn emit_mul(ty: ScalarType, a: &str, b: &str) -> String {
    let t = ty.c_name();
    match ty {
        ScalarType::F32 | ScalarType::F64 => format!("({a} * {b})"),
        ScalarType::U64 => format!("({a} != 0 && {b} > UINT64_MAX / {a}) ? UINT64_MAX : ({a} * {b})"),
        ScalarType::I64 => format!(
            "({a} == 0 || {b} == 0) ? INT64_C(0) \
             : (({a} > 0) == ({b} > 0)) \
               ? ((({a} > 0) ? ({a} > INT64_MAX / {b}) : ({a} < INT64_MAX / {b})) ? INT64_MAX : ({a} * {b})) \
               : ((({a} > 0) ? ({b} < INT64_MIN / {a}) : ({a} < INT64_MIN / {b})) ? INT64_MIN : ({a} * {b}))"
        ),
        ScalarType::U32 => format!(
            "(((uint64_t){a} * (uint64_t){b}) > (uint64_t)UINT32_MAX) ? UINT32_MAX : (uint32_t)((uint64_t){a} * (uint64_t){b})"
        ),
        _ => {
            // Every product of two ≤32-bit signed / ≤16-bit unsigned values fits int64_t.
            let w = format!("((int64_t){a} * (int64_t){b})");
            let max = int_max_macro(ty);
            let lo = int_min_macro(ty).map_or_else(|| format!("({t})0"), str::to_string);
            let lo_cmp = int_min_macro(ty).map_or_else(|| "(int64_t)0".to_string(), |m| format!("(int64_t){m}"));
            format!("({w} < {lo_cmp}) ? {lo} : ({w} > (int64_t){max}) ? {max} : ({t}){w}")
        }
    }
}

fn int_min_macro(ty: ScalarType) -> Option<&'static str> { min_macro(ty) }
fn int_max_macro(ty: ScalarType) -> &'static str { max_macro(ty).expect("integer type") }

#[cfg(test)]
mod tests {
    use crate::codegen::p1_generator::generate_p1_bundle;
    use crate::interpreter::model_builders::{conn, inp, out};
    use crate::schema::types::{Block, BlockKind, Model, ScalarType::*};
    use crate::validate::validate_model;
    use serde_json::json;

    fn blk(id: &str, kind: BlockKind, ports: Vec<crate::schema::types::PortDescriptor>, p: serde_json::Value) -> Block {
        Block { id: id.into(), kind, name: id.into(), ports, parameters: p }
    }

    /// in → op → out, with a Terminator on the inport too.
    fn model(op: Block) -> Model {
        Model {
            id: "m".into(),
            name: "M".into(),
            blocks: vec![
                blk("x", BlockKind::Inport, vec![out("x:o", "out", U8)], json!({})),
                op,
                blk("t", BlockKind::Terminator, vec![inp("t:i", "in", U8)], json!({})),
                blk("y", BlockKind::Outport, vec![inp("y:i", "in", U8)], json!({})),
            ],
            connections: vec![conn("c1", "x:o", "op:i"), conn("c2", "op:o", "y:i"), conn("c3", "x:o", "t:i")],
        }
    }

    #[test]
    fn rejects_bad_library_blocks_and_accepts_sinks() {
        let ok = model(blk("op", BlockKind::Shift, vec![inp("op:i", "in", U8), out("op:o", "out", U8)], json!({ "direction": "left", "count": 3 })));
        validate_model(&ok).expect("unsigned left shift + terminator validate");
        assert!(generate_p1_bundle(&ok, "test").unwrap().source.contains("<< 3U"));

        let code = |m: &Model| validate_model(m).unwrap_err()[0].code.clone();
        let bad_count = model(blk("op", BlockKind::Shift, vec![inp("op:i", "in", U8), out("op:o", "out", U8)], json!({ "count": 8 })));
        assert_eq!(code(&bad_count), "E006");
        let mut spoofed = model(blk("op", BlockKind::Delay, vec![inp("op:i", "in", U8), out("op:o", "out", U8)], json!({})));
        assert_eq!(code(&spoofed), "E008", "Delay input must not claim direct feedthrough");
        spoofed.blocks[1].ports[0].direct_feedthrough = false;
        validate_model(&spoofed).expect("Delay with non-feedthrough input");
        // A model the interpreter rejects (two Outports) must not yield C.
        let mut two_out = ok.clone();
        two_out.blocks.push(blk("y2", BlockKind::Outport, vec![inp("y2:i", "in", U8)], json!({})));
        two_out.connections.push(conn("c4", "x:o", "y2:i"));
        assert!(generate_p1_bundle(&two_out, "test").err().unwrap().to_string().contains("multiple Outport"));

        let float_only = model(blk("op", BlockKind::Rounding, vec![inp("op:i", "in", U8), out("op:o", "out", U8)], json!({})));
        assert_eq!(code(&float_only), "E008");
    }
}
