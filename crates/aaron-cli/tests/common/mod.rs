//! Shared helpers for MIL ↔ compiled-C comparison tests.

#![allow(dead_code)] // each test binary uses a subset

use std::path::Path;
use std::process::Command;

use aaron_core::codegen::ctypes::c_literal;
use aaron_core::ir::SignalValue;
use aaron_core::schema::types::ScalarType;
use serde_json::{json, Value};

/// First C compiler on PATH, if any.
pub fn find_cc() -> Option<&'static str> {
    ["cc", "gcc", "clang"].into_iter().find(|c| {
        Command::new(c).arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
    })
}

/// JSON parameter/stimulus form of `v` (finite floats only).
pub fn to_json(v: &SignalValue) -> Value {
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

/// C expression producing exactly `v` (floats via bit patterns so NaN/inf work).
pub fn c_arg(v: &SignalValue) -> String {
    match *v {
        SignalValue::F32(f) => format!("f32b(0x{:08x}U)", f.to_bits()),
        SignalValue::F64(f) => format!("f64b(UINT64_C(0x{:016x}))", f.to_bits()),
        _ => c_literal(v),
    }
}

/// Printed form of a result, identical for MIL and C (floats by bit
/// pattern; NaN only as "nan" since payloads may differ).
pub fn render(v: &SignalValue) -> String {
    match *v {
        SignalValue::Bool(b) => (b as u8).to_string(),
        SignalValue::F32(f) if f.is_nan() => "nan".into(),
        SignalValue::F64(f) if f.is_nan() => "nan".into(),
        SignalValue::F32(f) => format!("{:08x}", f.to_bits()),
        SignalValue::F64(f) => format!("{:016x}", f.to_bits()),
        int => int.as_i128().unwrap().to_string(),
    }
}

/// Name of the C print helper (see `PRELUDE`) for a result of type `ty`.
pub fn printer(ty: ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "pb",
        ScalarType::F32 => "pf",
        ScalarType::F64 => "pd",
        t if t.int_range().unwrap().0 < 0 => "pi",
        _ => "pu",
    }
}

pub const PRELUDE: &str = r#"#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
static inline float f32b(uint32_t b) { float f; memcpy(&f, &b, 4); return f; }
static inline double f64b(uint64_t b) { double d; memcpy(&d, &b, 8); return d; }
static inline void pb(bool v) { printf("%d\n", v ? 1 : 0); }
static inline void pi(long long v) { printf("%lld\n", v); }
static inline void pu(unsigned long long v) { printf("%llu\n", v); }
static inline void pf(float v) { uint32_t b; if (v != v) { puts("nan"); return; } memcpy(&b, &v, 4); printf("%08x\n", (unsigned)b); }
static inline void pd(double v) { uint64_t b; if (v != v) { puts("nan"); return; } memcpy(&b, &v, 8); printf("%016llx\n", (unsigned long long)b); }
"#;

/// Compile `main.c` plus `files` in one strict build (`-Werror`, UBSan incl.
/// float-cast-overflow where available), run it and return its stdout lines
/// and whether sanitizers were on. Panics on any warning, error or UB.
pub fn compile_and_run(cc: &str, dir: &Path, main: &str, files: &[(String, String)]) -> (Vec<String>, bool) {
    std::fs::write(dir.join("main.c"), main).unwrap();
    let mut sources = vec![dir.join("main.c")];
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
        if name.ends_with(".c") {
            sources.push(dir.join(name));
        }
    }
    let probe = dir.join("probe.c");
    std::fs::write(&probe, "int main(void) { return 0; }\n").unwrap();
    let san = ["-fsanitize=undefined,float-cast-overflow", "-fno-sanitize-recover=all"];
    let has_san = Command::new(cc).args(san).arg(&probe).arg("-o").arg(dir.join("probe"))
        .output().map(|o| o.status.success()).unwrap_or(false);

    let bin = dir.join("prog");
    let mut cmd = Command::new(cc);
    cmd.args(["-std=c11", "-O1", "-Wall", "-Wextra", "-Wpedantic", "-Werror", "-o"])
        .arg(&bin)
        .arg(format!("-I{}", dir.display()))
        .args(&sources);
    if has_san {
        cmd.args(san);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "program must compile cleanly:\n{}", String::from_utf8_lossy(&out.stderr));
    let run = Command::new(&bin).output().unwrap();
    assert!(run.status.success(), "program failed (UB?):\n{}", String::from_utf8_lossy(&run.stderr));
    (String::from_utf8_lossy(&run.stdout).lines().map(str::to_string).collect(), has_san)
}
