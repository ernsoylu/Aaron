//! MIL ↔ generated-C parity for every scalar type.
//!
//! For each operation × type (Add, Subtract, Bitwise AND, Compare, Saturation,
//! every Cast pair, Switch + Constant, Unit Delay) this builds a tiny model,
//! generates C with `generate_p1_bundle`, compiles all of it in ONE strict
//! build (`-Werror`, UBSan incl. float-cast-overflow where available), runs it
//! on edge-case inputs (type min/max, ±0, NaN, ±inf, values just past integer
//! limits) and compares every printed result with the reference interpreter.
//!
//! Floats are compared by bit pattern; NaN only as "nan" (payloads may differ).
//! Skips cleanly when no C compiler is on PATH.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::process::Command;

use aaron_core::calibration::CalibrationSnapshot;
use aaron_core::codegen::ctypes::c_literal;
use aaron_core::codegen::p1_generator::generate_p1_bundle;
use aaron_core::interpreter::{tick_step, SimState};
use aaron_core::ir::SignalValue;
use aaron_core::schema::types::{
    Block, BlockKind, Connection, Model, PortDescriptor, PortDirection, ScalarType,
};
use aaron_core::validate::validate_model;
use aaron_core::ENGINE_VERSION;
use serde_json::{json, Value};

// ── Model construction ───────────────────────────────────────────────────────

fn port(id: &str, name: &str, dir: PortDirection, ty: ScalarType, dft: bool) -> PortDescriptor {
    PortDescriptor {
        id: id.into(),
        name: name.into(),
        direction: dir,
        signal_type: ty,
        direct_feedthrough: dft,
    }
}

fn block(id: &str, kind: BlockKind, name: &str, ports: Vec<PortDescriptor>, params: Value) -> Block {
    Block { id: id.into(), kind, name: name.into(), ports, parameters: params }
}

/// `y = op(x0, x1, …)`: one Inport per entry of `in_tys`, the op block, one Outport.
fn op_model(fname: &str, kind: BlockKind, in_tys: &[ScalarType], out_ty: ScalarType, params: Value) -> Model {
    let dft = kind != BlockKind::UnitDelay;
    let mut blocks = Vec::new();
    let mut connections = Vec::new();
    let mut op_ports = Vec::new();
    for (i, ty) in in_tys.iter().enumerate() {
        let out_id = format!("blk-in{i}:out");
        blocks.push(block(
            &format!("blk-in{i}"),
            BlockKind::Inport,
            &format!("x{i}"),
            vec![port(&out_id, "out", PortDirection::Out, *ty, false)],
            json!({}),
        ));
        let op_in = format!("blk-op:x{i}");
        op_ports.push(port(&op_in, &format!("x{i}"), PortDirection::In, *ty, dft));
        connections.push(Connection { id: format!("c-in{i}"), from_port: out_id, to_port: op_in });
    }
    op_ports.push(port("blk-op:out", "out", PortDirection::Out, out_ty, dft));
    blocks.push(block("blk-op", kind, "op", op_ports, params));
    blocks.push(block(
        "blk-y",
        BlockKind::Outport,
        "y",
        vec![port("blk-y:in", "in", PortDirection::In, out_ty, true)],
        json!({}),
    ));
    connections.push(Connection { id: "c-out".into(), from_port: "blk-op:out".into(), to_port: "blk-y:in".into() });
    Model { id: format!("model-{fname}"), name: fname.into(), blocks, connections }
}

/// `y = control ? Constant(a) : Constant(b)`.
fn switch_const_model(fname: &str, ty: ScalarType, a: &SignalValue, b: &SignalValue) -> Model {
    let mut m = op_model(fname, BlockKind::Switch, &[ScalarType::Bool, ty, ty], ty, json!({}));
    // Replace inports 1 and 2 with constants.
    for (i, v) in [(1, a), (2, b)] {
        let blk = m.blocks.iter_mut().find(|b| b.id == format!("blk-in{i}")).unwrap();
        blk.kind = BlockKind::Constant;
        blk.name = format!("k{i}");
        blk.parameters = json!({ "value": to_json(v) });
    }
    m
}

fn to_json(v: &SignalValue) -> Value {
    match *v {
        SignalValue::Bool(b) => json!(b),
        SignalValue::F32(f) => json!(f as f64),
        SignalValue::F64(f) => json!(f),
        int => {
            let n = int.as_i128().unwrap();
            if n < 0 { json!(n as i64) } else { json!(n as u64) }
        }
    }
}

// ── Edge-case values ─────────────────────────────────────────────────────────

fn edge_values(ty: ScalarType) -> Vec<SignalValue> {
    match ty {
        ScalarType::Bool => vec![SignalValue::Bool(false), SignalValue::Bool(true)],
        ScalarType::F32 => [
            0.0, -0.0, 0.1, 1.5, -2.75, -0.5, 127.5, -128.5, 255.9, 65535.5,
            2147483520.0, 2147483648.0, -2147483904.0, 4294967296.0,
            9.223372e18, -9.223372e18, 1.8446744e19, f32::MAX, f32::MIN, 1e-45,
            f32::INFINITY, f32::NEG_INFINITY, f32::NAN,
        ]
        .into_iter()
        .map(SignalValue::F32)
        .collect(),
        ScalarType::F64 => [
            0.0, -0.0, 0.1, 1.5, -2.75, -0.5, 127.5, -128.5, 255.9, 65535.5,
            2147483647.5, -2147483648.5, 4294967295.5,
            9223372036854774784.0, 9223372036854775808.0, -9223372036854775808.0,
            -9223372036854777856.0, 18446744073709549568.0, 18446744073709551616.0,
            1e300, -1e300, f64::MAX, f64::MIN_POSITIVE, 5e-324,
            f64::INFINITY, f64::NEG_INFINITY, f64::NAN,
        ]
        .into_iter()
        .map(SignalValue::F64)
        .collect(),
        int => {
            let (lo, hi) = int.int_range().unwrap();
            let mut v = vec![lo, lo + 1, lo / 2, -1, 0, 1, 2, 7, 100, hi / 2, hi - 1, hi];
            v.retain(|x| (lo..=hi).contains(x));
            v.sort();
            v.dedup();
            v.into_iter().map(|x| SignalValue::from_i128_saturating(x, int)).collect()
        }
    }
}

// ── Value rendering (identical in Rust and C) ────────────────────────────────

/// C expression producing exactly `v` (floats via bit patterns so NaN/inf work).
fn c_arg(v: &SignalValue) -> String {
    match *v {
        SignalValue::F32(f) => format!("f32b(0x{:08x}U)", f.to_bits()),
        SignalValue::F64(f) => format!("f64b(UINT64_C(0x{:016x}))", f.to_bits()),
        _ => c_literal(v),
    }
}

fn render(v: &SignalValue) -> String {
    match *v {
        SignalValue::Bool(b) => (b as u8).to_string(),
        SignalValue::F32(f) if f.is_nan() => "nan".into(),
        SignalValue::F64(f) if f.is_nan() => "nan".into(),
        SignalValue::F32(f) => format!("{:08x}", f.to_bits()),
        SignalValue::F64(f) => format!("{:016x}", f.to_bits()),
        int => int.as_i128().unwrap().to_string(),
    }
}

/// Name of the C print helper for a result of type `ty`.
fn printer(ty: ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "pb",
        ScalarType::F32 => "pf",
        ScalarType::F64 => "pd",
        t if t.int_range().unwrap().0 < 0 => "pi",
        _ => "pu",
    }
}

const PRELUDE: &str = r#"#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
static float f32b(uint32_t b) { float f; memcpy(&f, &b, 4); return f; }
static double f64b(uint64_t b) { double d; memcpy(&d, &b, 8); return d; }
static void pb(bool v) { printf("%d\n", v ? 1 : 0); }
static void pi(long long v) { printf("%lld\n", v); }
static void pu(unsigned long long v) { printf("%llu\n", v); }
static void pf(float v) { uint32_t b; if (v != v) { puts("nan"); return; } memcpy(&b, &v, 4); printf("%08x\n", (unsigned)b); }
static void pd(double v) { uint64_t b; if (v != v) { puts("nan"); return; } memcpy(&b, &v, 8); printf("%016llx\n", (unsigned long long)b); }
"#;

// ── Test plan ────────────────────────────────────────────────────────────────

struct Plan {
    files: Vec<(String, String)>, // (file name, contents)
    main_body: String,
    expected: Vec<(String, String)>, // (case description, rendered result)
}

impl Plan {
    fn add_bundle(&mut self, model: &Model) {
        let b = generate_p1_bundle(model, ENGINE_VERSION)
            .unwrap_or_else(|e| panic!("generate {}: {e}", model.name));
        self.files.push((format!("{}.h", model.name), b.header));
        self.files.push((format!("{}.c", model.name), b.source));
        writeln!(self.main_body, "#include \"{}.h\"", model.name).unwrap();
    }

    /// Pure function: one call per input tuple.
    fn pure_cases(&mut self, model: &Model, inputs: &[Vec<SignalValue>]) {
        self.add_bundle(model);
        let graph = validate_model(model).unwrap_or_else(|d| panic!("validate {}: {d:?}", model.name));
        let mut body = String::new();
        for args in inputs {
            let ins: BTreeMap<_, _> = graph.input_port_ids.iter().cloned().zip(args.iter().copied()).collect();
            let want = tick_step(&mut SimState::new(), &graph, &ins, &CalibrationSnapshot::empty())
                .unwrap_or_else(|e| panic!("interpret {}: {e:?}", model.name));
            let call_args: Vec<String> = args.iter().map(c_arg).collect();
            writeln!(body, "    {}({}({}));", printer(graph.output_type), model.name, call_args.join(", ")).unwrap();
            self.expected.push((format!("{}({})", model.name, args.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join(", ")), render(&want)));
        }
        self.main_body.push_str(&format!("static void run_{}(void) {{\n{body}}}\n", model.name));
    }

    /// Stateful (Unit Delay) function: one Step per input, in order.
    fn stateful_cases(&mut self, model: &Model, inputs: &[SignalValue]) {
        self.add_bundle(model);
        let graph = validate_model(model).unwrap();
        let f = &model.name;
        let mut body = format!("    {f}_State st; {f}_In in; {f}_Out out;\n    {f}_Init(&st);\n");
        let mut state = SimState::new();
        for x in inputs {
            let ins: BTreeMap<_, _> = [(graph.input_port_ids[0].clone(), *x)].into();
            let want = tick_step(&mut state, &graph, &ins, &CalibrationSnapshot::empty()).unwrap();
            writeln!(body, "    in.x0 = {}; {f}_Step(&st, &in, &out); {}(out.y);", c_arg(x), printer(graph.output_type)).unwrap();
            self.expected.push((format!("{f} step x0={x:?}"), render(&want)));
        }
        self.main_body.push_str(&format!("static void run_{f}(void) {{\n{body}}}\n"));
    }
}

fn pairs(vals: &[SignalValue]) -> Vec<Vec<SignalValue>> {
    vals.iter().flat_map(|a| vals.iter().map(move |b| vec![*a, *b])).collect()
}

fn tag(ty: ScalarType) -> String {
    format!("{ty:?}").to_lowercase()
}

#[test]
fn every_type_and_op_matches_the_interpreter_in_c() {
    let cc = ["cc", "gcc", "clang"].into_iter().find(|c| {
        Command::new(c).arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
    });
    let Some(cc) = cc else {
        eprintln!("SKIP — no C compiler found");
        return;
    };

    let mut plan = Plan { files: Vec::new(), main_body: String::new(), expected: Vec::new() };
    let numeric: Vec<ScalarType> = ScalarType::ALL.into_iter().filter(|t| t.is_numeric()).collect();

    for &ty in &numeric {
        let t = tag(ty);
        let vals = edge_values(ty);
        plan.pure_cases(&op_model(&format!("Add_{t}"), BlockKind::Add, &[ty, ty], ty, json!({})), &pairs(&vals));
        plan.pure_cases(&op_model(&format!("Sub_{t}"), BlockKind::Subtract, &[ty, ty], ty, json!({})), &pairs(&vals));
        if ty.is_int() {
            plan.pure_cases(&op_model(&format!("BAnd_{t}"), BlockKind::BitwiseAnd, &[ty, ty], ty, json!({})), &pairs(&vals));
        }
        // Saturation: interior bounds, plus bounds at the type limits (vacuous tests skipped).
        let bounds: Vec<(SignalValue, SignalValue)> = if ty.is_float() {
            let f = |x: f64| SignalValue::from_json(&json!(x), &ty).unwrap();
            vec![(f(-1.5), f(2.5))]
        } else {
            let (lo, hi) = ty.int_range().unwrap();
            let s = |x: i128| SignalValue::from_i128_saturating(x, ty);
            vec![(s(if lo < 0 { -3 } else { 3 }), s(100)), (s(lo), s(100)), (s(3), s(hi))]
        };
        for (i, (lo, hi)) in bounds.iter().enumerate() {
            let m = op_model(&format!("Sat{i}_{t}"), BlockKind::Saturation, &[ty], ty,
                json!({ "lower": to_json(lo), "upper": to_json(hi) }));
            plan.pure_cases(&m, &vals.iter().map(|v| vec![*v]).collect::<Vec<_>>());
        }
        // Every cast pair.
        for &dst in &numeric {
            let m = op_model(&format!("Cast_{t}_to_{}", tag(dst)), BlockKind::Cast, &[ty], dst, json!({}));
            plan.pure_cases(&m, &vals.iter().map(|v| vec![*v]).collect::<Vec<_>>());
        }
    }

    for ty in ScalarType::ALL {
        let t = tag(ty);
        let vals = edge_values(ty);
        for (name, op) in [("Ge", ">="), ("Le", "<="), ("Ne", "!=")] {
            let m = op_model(&format!("Cmp{name}_{t}"), BlockKind::Compare, &[ty, ty], ScalarType::Bool, json!({ "op": op }));
            plan.pure_cases(&m, &pairs(&vals));
        }
        // Switch over two constants: exercises literals at the type extremes.
        let finite: Vec<SignalValue> = vals.iter().copied().filter(|v| v.as_f64().is_finite()).collect();
        let (a, b) = (finite[finite.len() - 1], finite[0]);
        let m = switch_const_model(&format!("SwK_{t}"), ty, &a, &b);
        plan.pure_cases(&m, &[vec![SignalValue::Bool(true)], vec![SignalValue::Bool(false)]]);
        // Unit Delay: initial value then the previous input.
        let m = op_model(&format!("Dly_{t}"), BlockKind::UnitDelay, &[ty], ty, json!({ "initial_value": to_json(&a) }));
        plan.stateful_cases(&m, &vals);
    }

    // ── Build one program and run it ──
    let dir = tempfile::tempdir().unwrap();
    let mut main = String::from(PRELUDE);
    main.push_str(&plan.main_body);
    main.push_str("int main(void) {\n");
    for (name, _) in plan.files.iter().filter(|(n, _)| n.ends_with(".c")) {
        writeln!(main, "    run_{}();", name.trim_end_matches(".c")).unwrap();
    }
    main.push_str("    return 0;\n}\n");
    std::fs::write(dir.path().join("main.c"), &main).unwrap();
    let mut sources = vec![dir.path().join("main.c")];
    for (name, text) in &plan.files {
        std::fs::write(dir.path().join(name), text).unwrap();
        if name.ends_with(".c") {
            sources.push(dir.path().join(name));
        }
    }

    let probe = dir.path().join("probe.c");
    std::fs::write(&probe, "int main(void) { return 0; }\n").unwrap();
    let san = ["-fsanitize=undefined,float-cast-overflow", "-fno-sanitize-recover=all"];
    let has_san = Command::new(cc).args(san).arg(&probe).arg("-o").arg(dir.path().join("probe"))
        .output().map(|o| o.status.success()).unwrap_or(false);

    let bin = dir.path().join("parity");
    let mut cmd = Command::new(cc);
    cmd.args(["-std=c11", "-O1", "-Wall", "-Wextra", "-Wpedantic", "-Werror", "-o"])
        .arg(&bin)
        .arg(format!("-I{}", dir.path().display()))
        .args(&sources);
    if has_san {
        cmd.args(san);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "parity program must compile cleanly:\n{}", String::from_utf8_lossy(&out.stderr));

    let run = Command::new(&bin).output().unwrap();
    assert!(run.status.success(), "parity program failed (UB?):\n{}", String::from_utf8_lossy(&run.stderr));
    let got: Vec<String> = String::from_utf8_lossy(&run.stdout).lines().map(str::to_string).collect();
    assert_eq!(got.len(), plan.expected.len(), "one output line per case");

    let mismatches: Vec<String> = plan.expected.iter().zip(&got)
        .filter(|((_, want), got)| want != *got)
        .map(|((case, want), got)| format!("{case}: MIL={want} C={got}"))
        .collect();
    eprintln!(
        "type parity: {} cases, {} C functions, {} mismatches (sanitizers: {has_san})",
        got.len(),
        sources.len() - 1,
        mismatches.len()
    );
    assert!(mismatches.is_empty(), "MIL/C mismatches:\n{}", mismatches.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
