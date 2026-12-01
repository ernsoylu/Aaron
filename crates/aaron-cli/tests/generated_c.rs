//! T07 generated C integration tests.
//!
//! For each of the three P1 functions, this test:
//!   1. Generates C source + header using `generate_p1_bundle`.
//!   2. Writes a typed test harness C file with the F13 / F12 fixture vectors.
//!   3. Compiles with strict C11 flags and UBSan where available.
//!   4. Executes the binary and asserts the correct output.
//!
//! Requirements: ARN-CGEN-001, ARN-CGEN-002, ARN-EMIT-002, ARN-FIX-001,
//!               ARN-FIX-002, ARN-FIX-003, ARN-STATE-001.
//!
//! Skip behavior: if no C compiler is found on PATH, all compile tests print
//! "SKIP" and pass cleanly.  Symbol-validation tests do not require a compiler.

use std::process::Command;
use aaron_core::codegen::p1_generator::{generate_p1_bundle, validate_c_symbol};
use aaron_core::interpreter::model_builders::{
    fan_latch_model, flag_at_bit7_model, limit_fan_demand_model,
};
use aaron_core::ENGINE_VERSION;

// ── Compiler detection ────────────────────────────────────────────────────────

fn find_cc() -> Option<String> {
    for c in &["clang", "gcc", "cc"] {
        if Command::new(c)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(c.to_string());
        }
    }
    None
}

/// True if the compiler supports UBSan (clang or gcc).
fn supports_ubsan(cc: &str) -> bool {
    // Test by compiling a trivial source with -fsanitize=undefined
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("ubsan_test.c");
    std::fs::write(&src, "int main(void) { return 0; }\n").unwrap();
    let bin = dir.path().join("ubsan_test");
    Command::new(cc)
        .args(["-std=c11", "-fsanitize=undefined", "-o"])
        .arg(&bin)
        .arg(&src)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

// ── Evidence printer ──────────────────────────────────────────────────────────

fn evidence(key: &str, val: &str) {
    eprintln!("  {key:<32} {val}");
}

// ── Compile + run helper ──────────────────────────────────────────────────────

struct CompileRun {
    cc: String,
    ubsan: bool,
}

impl CompileRun {
    fn new(cc: String) -> Self {
        let ubsan = supports_ubsan(&cc);
        Self { cc, ubsan }
    }

    /// Compile `src_files` (C sources) + `harness` into `bin`.
    /// Returns Ok(stdout_string) on success, Err(stderr) on compile error.
    fn compile_and_run(
        &self,
        src_files: &[&std::path::Path],
        harness: &std::path::Path,
        include_dir: &std::path::Path,
        bin: &std::path::Path,
    ) -> Result<String, String> {
        let mut cmd = Command::new(&self.cc);
        cmd.args(["-std=c11", "-Wall", "-Wextra", "-Wpedantic"]);
        if self.ubsan {
            cmd.arg("-fsanitize=undefined");
        }
        cmd.arg("-o").arg(bin).arg(harness);
        for src in src_files {
            cmd.arg(src);
        }
        cmd.arg(format!("-I{}", include_dir.display()));

        let out = cmd.output().map_err(|e| format!("spawn failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }

        let run = Command::new(bin)
            .output()
            .map_err(|e| format!("exec failed: {e}"))?;
        if !run.status.success() {
            return Err(format!(
                "harness exited {}\nstdout:\n{}\nstderr:\n{}",
                run.status,
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr)
            ));
        }
        Ok(String::from_utf8_lossy(&run.stdout).to_string())
    }
}

// ── LimitFanDemand ────────────────────────────────────────────────────────────

#[test]
fn generated_c_limit_fan_demand() {
    // F13: inputs [-5, 0, 42, 100, 130] → outputs [0, 0, 42, 100, 100] (ARN-FIX-001)
    let model = limit_fan_demand_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION)
        .expect("LimitFanDemand generation must succeed");

    // Structural assertions (no compiler needed)
    assert!(!bundle.is_stateful, "LimitFanDemand is pure");
    assert!(
        bundle.header.contains("uint8_t LimitFanDemand(int16_t request_pct);"),
        "exact prototype required\n---header---\n{}",
        bundle.header
    );
    assert!(bundle.source.contains("_Static_assert"), "must have target assertions");
    assert!(bundle.source.contains("/* aaron:"), "must have source-map comments");

    // Source must widen to int32_t, saturate-narrow to int16_t, then cast to uint8_t
    assert!(bundle.source.contains("int32_t"), "must widen to int32_t for cast");
    assert!(bundle.source.contains("> (int32_t)255) ? (uint8_t)255"), "must have u8 saturation");

    eprintln!("\n╔══ T07 generated_c_limit_fan_demand ══╗");
    evidence("function_name",   &bundle.function_name);
    evidence("source_digest",   &bundle.source_digest.hex[..16]);
    evidence("build_fp_digest", &bundle.build_fingerprint_digest.hex[..16]);

    let cc = match find_cc() {
        Some(c) => c,
        None => {
            evidence("native_lane", "SKIP — no C compiler found");
            eprintln!("╚═══════════════════════════════════╝");
            return;
        }
    };

    let cr = CompileRun::new(cc.clone());
    evidence("compiler", &cc);
    evidence("ubsan",    if cr.ubsan { "yes" } else { "no" });

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("LimitFanDemand.c");
    let hdr_path = dir.path().join("LimitFanDemand.h");
    let harness_path = dir.path().join("harness_lfd.c");
    let bin_path = dir.path().join("harness_lfd_bin");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    // F13 test harness: inputs [-5,0,42,100,130] → [0,0,42,100,100]
    let harness = r#"
#include "LimitFanDemand.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    struct { int16_t input; uint8_t expected; } cases[] = {
        {(int16_t)-5,   (uint8_t)0},
        {(int16_t)0,    (uint8_t)0},
        {(int16_t)42,   (uint8_t)42},
        {(int16_t)100,  (uint8_t)100},
        {(int16_t)130,  (uint8_t)100},
    };
    int failures = 0;
    int n = (int)(sizeof cases / sizeof cases[0]);
    for (int i = 0; i < n; i++) {
        uint8_t actual = LimitFanDemand(cases[i].input);
        if (actual != cases[i].expected) {
            printf("FAIL LimitFanDemand(%d): expected %d got %d\n",
                   (int)cases[i].input, (int)cases[i].expected, (int)actual);
            failures++;
        } else {
            printf("PASS LimitFanDemand(%d) = %d\n",
                   (int)cases[i].input, (int)actual);
        }
    }
    if (failures == 0) { printf("ALL_PASS\n"); return 0; }
    printf("FAILURES %d\n", failures);
    return 1;
}
"#;
    std::fs::write(&harness_path, harness).unwrap();

    let stdout = cr.compile_and_run(
        &[src_path.as_path()],
        &harness_path,
        dir.path(),
        &bin_path,
    ).unwrap_or_else(|e| panic!("LimitFanDemand compile/run failed:\n{e}\n---source---\n{}", bundle.source));

    evidence("harness_output", stdout.trim());
    assert!(stdout.contains("ALL_PASS"), "F13 LimitFanDemand must pass all vectors\n{stdout}");
    eprintln!("╚════════════════════════════════════╝");
}

// ── FlagAtBit7 ────────────────────────────────────────────────────────────────

#[test]
fn generated_c_flag_at_bit7() {
    // F13: inputs [0x00,0x7F,0x80,0xFF] → [false,false,true,true] (ARN-FIX-002)
    let model = flag_at_bit7_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION)
        .expect("FlagAtBit7 generation must succeed");

    assert!(!bundle.is_stateful, "FlagAtBit7 is pure");
    assert!(
        bundle.header.contains("bool FlagAtBit7(uint8_t value);"),
        "exact prototype required\n---header---\n{}",
        bundle.header
    );
    assert!(bundle.source.contains("<stdbool.h>"), "must include stdbool.h for bool return");
    assert!(bundle.source.contains("/* aaron:"), "must have source-map comments");

    eprintln!("\n╔══ T07 generated_c_flag_at_bit7 ══╗");
    evidence("function_name",   &bundle.function_name);
    evidence("source_digest",   &bundle.source_digest.hex[..16]);

    let cc = match find_cc() {
        Some(c) => c,
        None => { evidence("native_lane", "SKIP — no C compiler found"); return; }
    };
    let cr = CompileRun::new(cc.clone());
    evidence("compiler", &cc);

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("FlagAtBit7.c");
    let hdr_path = dir.path().join("FlagAtBit7.h");
    let harness_path = dir.path().join("harness_fab7.c");
    let bin_path = dir.path().join("harness_fab7_bin");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    // F13 test harness
    let harness = r#"
#include "FlagAtBit7.h"
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>

int main(void) {
    struct { uint8_t input; bool expected; } cases[] = {
        {(uint8_t)0x00, false},
        {(uint8_t)0x7F, false},
        {(uint8_t)0x80, true},
        {(uint8_t)0xFF, true},
    };
    int failures = 0;
    int n = (int)(sizeof cases / sizeof cases[0]);
    for (int i = 0; i < n; i++) {
        bool actual = FlagAtBit7(cases[i].input);
        if (actual != cases[i].expected) {
            printf("FAIL FlagAtBit7(0x%02X): expected %d got %d\n",
                   (unsigned)cases[i].input, (int)cases[i].expected, (int)actual);
            failures++;
        } else {
            printf("PASS FlagAtBit7(0x%02X) = %d\n",
                   (unsigned)cases[i].input, (int)actual);
        }
    }
    if (failures == 0) { printf("ALL_PASS\n"); return 0; }
    printf("FAILURES %d\n", failures);
    return 1;
}
"#;
    std::fs::write(&harness_path, harness).unwrap();

    let stdout = cr.compile_and_run(
        &[src_path.as_path()],
        &harness_path,
        dir.path(),
        &bin_path,
    ).unwrap_or_else(|e| panic!("FlagAtBit7 compile/run failed:\n{e}\n---source---\n{}", bundle.source));

    evidence("harness_output", stdout.trim());
    assert!(stdout.contains("ALL_PASS"), "F13 FlagAtBit7 must pass all vectors\n{stdout}");
    eprintln!("╚════════════════════════════════════╝");
}

// ── FanLatch ──────────────────────────────────────────────────────────────────

#[test]
fn generated_c_fan_latch() {
    // F13: 7-step trace → [0,100,100,0,100,100,0] (ARN-FIX-003)
    let model = fan_latch_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION)
        .expect("FanLatch generation must succeed");

    assert!(bundle.is_stateful, "FanLatch is stateful");

    // Structural assertions (no compiler needed)
    assert!(bundle.header.contains("FanLatch_State"), "must have State typedef");
    assert!(bundle.header.contains("FanLatch_In"),    "must have In typedef");
    assert!(bundle.header.contains("FanLatch_Cal"),   "must have Cal typedef");
    assert!(bundle.header.contains("FanLatch_Out"),   "must have Out typedef");
    assert!(
        bundle.header.contains("void FanLatch_Init(FanLatch_State *state);"),
        "_Init prototype required\n---header---\n{}",
        bundle.header
    );
    assert!(
        bundle.header.contains("void FanLatch_Step(FanLatch_State *state, const FanLatch_In *in,"),
        "_Step prototype required\n---header---\n{}",
        bundle.header
    );
    assert!(
        bundle.header.contains("const FanLatch_Cal *cal, FanLatch_Out *out);"),
        "_Step Cal parameter required\n---header---\n{}",
        bundle.header
    );

    // Source must have all three phases
    assert!(bundle.source.contains("Phase 1: read Unit Delay state"));
    assert!(bundle.source.contains("Phase 2: combinational evaluation"));
    assert!(bundle.source.contains("Phase 3: commit Unit Delay state"));

    eprintln!("\n╔══ T07 generated_c_fan_latch ══╗");
    evidence("function_name",   &bundle.function_name);
    evidence("source_digest",   &bundle.source_digest.hex[..16]);
    evidence("stateful",        "yes");

    let cc = match find_cc() {
        Some(c) => c,
        None => { evidence("native_lane", "SKIP — no C compiler found"); return; }
    };
    let cr = CompileRun::new(cc.clone());
    evidence("compiler", &cc);
    evidence("ubsan",    if cr.ubsan { "yes" } else { "no" });

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("FanLatch.c");
    let hdr_path = dir.path().join("FanLatch.h");
    let harness_path = dir.path().join("harness_fl.c");
    let bin_path = dir.path().join("harness_fl_bin");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    // Extract the actual state field name from generated header to use in harness.
    // State field is the UnitDelay block name: "prev_cmd" → "prev_cmd" in struct.
    // Determine it by finding "bool " in the State struct body.
    // For robustness, build the harness using the known model builder names
    // (which we control): blk-delay → "prev_cmd", inports by block name, etc.
    //
    // F13 fixture vectors (design section 10, fixture F13):
    //   temps:    [870, 900, 880, 850, 870, 880, 840]
    //   valids:   [true, true, true, true, false, true, true]
    //   cut_in:   900, cut_out: 850
    //   expected: [0, 100, 100, 0, 100, 100, 0]
    let harness = r#"
#include "FanLatch.h"
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>

int main(void) {
    FanLatch_State state;
    FanLatch_Cal   cal;
    FanLatch_In    in;
    FanLatch_Out   out;

    cal.cut_in  = (int16_t)900;
    cal.cut_out = (int16_t)850;

    FanLatch_Init(&state);

    int16_t temps[7]    = {870, 900, 880, 850, 870, 880, 840};
    int     valids[7]   = {1,   1,   1,   1,   0,   1,   1  };
    uint8_t expected[7] = {0,   100, 100, 0,   100, 100, 0  };

    int failures = 0;
    for (int t = 0; t < 7; t++) {
        in.temp_raw = temps[t];
        in.valid    = (bool)valids[t];
        FanLatch_Step(&state, &in, &cal, &out);
        if (out.duty_pct != expected[t]) {
            printf("FAIL tick %d: temp=%d valid=%d expected=%d got=%d\n",
                   t, (int)in.temp_raw, valids[t],
                   (int)expected[t], (int)out.duty_pct);
            failures++;
        } else {
            printf("PASS tick %d: duty=%d\n", t, (int)out.duty_pct);
        }
    }
    if (failures == 0) { printf("ALL_PASS\n"); return 0; }
    printf("FAILURES %d\n", failures);
    return 1;
}
"#;
    std::fs::write(&harness_path, harness).unwrap();

    let stdout = cr.compile_and_run(
        &[src_path.as_path()],
        &harness_path,
        dir.path(),
        &bin_path,
    ).unwrap_or_else(|e| {
        panic!(
            "FanLatch compile/run failed:\n{e}\n---source---\n{}\n---header---\n{}",
            bundle.source, bundle.header
        )
    });

    evidence("harness_output", stdout.trim());
    assert!(stdout.contains("ALL_PASS"), "F13 FanLatch 7-tick trace must pass\n{stdout}");
    eprintln!("╚════════════════════════════════════╝");
}

// ── F13 instance isolation (ARN-STATE-001) ────────────────────────────────────

#[test]
fn generated_c_fan_latch_instance_isolation() {
    // Two independent FanLatch instances interleaved must produce the same
    // per-instance output as when each runs alone (ARN-STATE-001.03).
    let model = fan_latch_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

    let cc = match find_cc() {
        Some(c) => c,
        None => { eprintln!("SKIP — no C compiler found"); return; }
    };
    let cr = CompileRun::new(cc);

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("FanLatch.c");
    let hdr_path = dir.path().join("FanLatch.h");
    let harness_path = dir.path().join("harness_isolation.c");
    let bin_path = dir.path().join("harness_isolation_bin");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    // Instance A: standard 7-tick fixture → [0,100,100,0,100,100,0]
    // Instance B: all temp=850, valid=true → all below cut_out=850, so once prev=false stays 0
    let harness = r#"
#include "FanLatch.h"
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>

int main(void) {
    FanLatch_State stA, stB;
    FanLatch_Cal   cal;
    FanLatch_In    inA, inB;
    FanLatch_Out   outA, outB;

    cal.cut_in  = (int16_t)900;
    cal.cut_out = (int16_t)850;

    FanLatch_Init(&stA);
    FanLatch_Init(&stB);

    int16_t tempsA[7]    = {870, 900, 880, 850, 870, 880, 840};
    int     validsA[7]   = {1,   1,   1,   1,   0,   1,   1  };
    uint8_t expectedA[7] = {0,   100, 100, 0,   100, 100, 0  };

    /* Instance B: temp always 870 (between cut_out and cut_in), valid=true.
       After reset: prev_cmd=false → stays 0 all 7 ticks. */
    int16_t tempB   = 870;
    uint8_t expB[7] = {0, 0, 0, 0, 0, 0, 0};

    int failures = 0;
    for (int t = 0; t < 7; t++) {
        /* Interleave: A first, then B */
        inA.temp_raw = tempsA[t];
        inA.valid    = (bool)validsA[t];
        FanLatch_Step(&stA, &inA, &cal, &outA);

        inB.temp_raw = tempB;
        inB.valid    = true;
        FanLatch_Step(&stB, &inB, &cal, &outB);

        if (outA.duty_pct != expectedA[t]) {
            printf("FAIL_A tick %d: expected=%d got=%d\n", t, (int)expectedA[t], (int)outA.duty_pct);
            failures++;
        }
        if (outB.duty_pct != expB[t]) {
            printf("FAIL_B tick %d: expected=%d got=%d\n", t, (int)expB[t], (int)outB.duty_pct);
            failures++;
        }
    }
    if (failures == 0) { printf("ALL_PASS\n"); return 0; }
    printf("FAILURES %d\n", failures);
    return 1;
}
"#;
    std::fs::write(&harness_path, harness).unwrap();

    let stdout = cr.compile_and_run(
        &[src_path.as_path()],
        &harness_path,
        dir.path(),
        &bin_path,
    ).unwrap_or_else(|e| panic!("FanLatch isolation compile/run failed:\n{e}"));

    assert!(stdout.contains("ALL_PASS"), "FanLatch instance isolation must pass\n{stdout}");
}

// ── F06: layout-only edit preserves source bytes ──────────────────────────────

#[test]
fn generated_c_layout_edit_preserves_source() {
    // A layout change (block positions) must not affect generated source.
    // Since Model has no layout fields, two generations with the same model
    // are identical. This verifies the structural guarantee (ARN-EDIT-001.09).
    let model1 = limit_fan_demand_model();
    let mut model2 = limit_fan_demand_model();
    // Reverse block order = different serialized order, same stable IDs
    model2.blocks.reverse();

    let b1 = generate_p1_bundle(&model1, ENGINE_VERSION).unwrap();
    let b2 = generate_p1_bundle(&model2, ENGINE_VERSION).unwrap();

    assert_eq!(
        b1.source, b2.source,
        "serialization-order change must not affect source"
    );
    assert_eq!(
        b1.source_digest, b2.source_digest,
        "source digest must be stable"
    );
    assert_eq!(
        b1.build_fingerprint_digest, b2.build_fingerprint_digest,
        "build fingerprint must be stable for layout-only change"
    );
}

// ── Symbol validation ─────────────────────────────────────────────────────────

#[test]
fn generated_c_invalid_symbol_rejected() {
    // A model whose function name is a reserved C keyword or invalid identifier
    // must fail generation (ARN-CGEN-002.08).
    let reserved = ["int", "void", "struct", "bool", "true", "false", "NULL"];
    for name in &reserved {
        let mut m = limit_fan_demand_model();
        m.name = name.to_string();
        assert!(
            generate_p1_bundle(&m, ENGINE_VERSION).is_err(),
            "model named '{name}' (reserved) must fail generation"
        );
    }

    let invalid = ["123bad", "my-func", "", "has space"];
    for name in &invalid {
        let mut m = limit_fan_demand_model();
        m.name = name.to_string();
        assert!(
            generate_p1_bundle(&m, ENGINE_VERSION).is_err(),
            "model named '{name}' (invalid identifier) must fail generation"
        );
    }
}

#[test]
fn generated_c_symbol_validation_standalone() {
    // validate_c_symbol is usable independently for interface editor preview
    assert!(validate_c_symbol("LimitFanDemand").is_ok());
    assert!(validate_c_symbol("FanLatch").is_ok());
    assert!(validate_c_symbol("_helper").is_ok());
    assert!(validate_c_symbol("void").is_err());
    assert!(validate_c_symbol("int16_t").is_err());
    assert!(validate_c_symbol("3bad").is_err());
}

// ── F06: prior bundle preserved on failure ────────────────────────────────────

#[test]
fn generated_c_prior_bundle_preserved_on_failure() {
    // A generation failure must not corrupt any previously returned bundle.
    // generate_p1_bundle returns by value; on error it returns Err and leaves
    // prior data untouched. We verify byte-identical re-generation.
    let model = limit_fan_demand_model();
    let good = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

    // Attempt a failing generation
    let mut bad_model = limit_fan_demand_model();
    bad_model.name = "void".to_string();
    assert!(generate_p1_bundle(&bad_model, ENGINE_VERSION).is_err());

    // Re-generate the good model: must be byte-identical (ARN-CGEN-001.06)
    let re = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
    assert_eq!(good.source, re.source, "prior bundle must remain stable after a failed attempt");
    assert_eq!(good.source_digest, re.source_digest);
}

// ── F05: strict C11 compilation of primitive numeric cases ───────────────────

#[test]
fn generated_c_f05_primitive_numeric_compiles() {
    // F05 verifies that the saturating arithmetic patterns compile cleanly.
    // LimitFanDemand contains i16 → saturation → u8 cast, covering F05.
    let model = limit_fan_demand_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

    let cc = match find_cc() {
        Some(c) => c,
        None => { eprintln!("SKIP — no C compiler found"); return; }
    };
    let cr = CompileRun::new(cc);

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("LimitFanDemand.c");
    let hdr_path = dir.path().join("LimitFanDemand.h");
    let obj_path = dir.path().join("LimitFanDemand.o");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    // Compile source-only (no harness) to verify strict C11 compliance
    let mut cmd = Command::new(&cr.cc);
    cmd.args(["-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-c", "-o"]);
    cmd.arg(&obj_path).arg(&src_path)
       .arg(format!("-I{}", dir.path().display()));
    if cr.ubsan {
        cmd.arg("-fsanitize=undefined");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "F05: LimitFanDemand source must compile as strict C11\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    eprintln!("F05: LimitFanDemand compiled cleanly under strict C11{}",
              if cr.ubsan { " + UBSan" } else { "" });
}

// ── Compilation of FlagAtBit7 source-only ────────────────────────────────────

#[test]
fn generated_c_flag_at_bit7_strict_c11() {
    let model = flag_at_bit7_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

    let cc = match find_cc() {
        Some(c) => c,
        None => { eprintln!("SKIP — no C compiler found"); return; }
    };
    let cr = CompileRun::new(cc);

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("FlagAtBit7.c");
    let hdr_path = dir.path().join("FlagAtBit7.h");
    let obj_path = dir.path().join("FlagAtBit7.o");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    let mut cmd = Command::new(&cr.cc);
    cmd.args(["-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-c", "-o"]);
    cmd.arg(&obj_path).arg(&src_path)
       .arg(format!("-I{}", dir.path().display()));
    if cr.ubsan {
        cmd.arg("-fsanitize=undefined");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "FlagAtBit7 source must compile as strict C11\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ── Compilation of FanLatch source-only ──────────────────────────────────────

#[test]
fn generated_c_fan_latch_strict_c11() {
    let model = fan_latch_model();
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

    let cc = match find_cc() {
        Some(c) => c,
        None => { eprintln!("SKIP — no C compiler found"); return; }
    };
    let cr = CompileRun::new(cc);

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("FanLatch.c");
    let hdr_path = dir.path().join("FanLatch.h");
    let obj_path = dir.path().join("FanLatch.o");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();

    let mut cmd = Command::new(&cr.cc);
    cmd.args(["-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-c", "-o"]);
    cmd.arg(&obj_path).arg(&src_path)
       .arg(format!("-I{}", dir.path().display()));
    if cr.ubsan {
        cmd.arg("-fsanitize=undefined");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "FanLatch source must compile as strict C11\nstderr:\n{}\n---source---\n{}\n---header---\n{}",
        String::from_utf8_lossy(&out.stderr),
        bundle.source,
        bundle.header
    );
    eprintln!(
        "FanLatch compiled cleanly under strict C11{}",
        if cr.ubsan { " + UBSan" } else { "" }
    );
}

#[test]
fn generated_c_duplicate_block_names_compile() {
    // The web editor names blocks after their palette label, so two "Add"
    // blocks share a name. Worst case: every block has the same, space-y name.
    let mut model = fan_latch_model();
    for b in &mut model.blocks {
        b.name = "Unit Delay".to_string();
    }
    let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
    assert!(bundle.source.contains("Unit_Delay_2"), "clashing names must be suffixed");

    let cc = match find_cc() {
        Some(c) => c,
        None => { eprintln!("SKIP — no C compiler found"); return; }
    };
    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join("FanLatch.c");
    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(dir.path().join("FanLatch.h"), &bundle.header).unwrap();
    let out = Command::new(&cc)
        .args(["-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-Werror", "-c", "-o"])
        .arg(dir.path().join("FanLatch.o"))
        .arg(&src_path)
        .arg(format!("-I{}", dir.path().display()))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "duplicate-name model must compile\nstderr:\n{}\n---source---\n{}",
        String::from_utf8_lossy(&out.stderr),
        bundle.source
    );
}
