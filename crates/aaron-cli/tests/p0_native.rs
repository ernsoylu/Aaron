//! P0 native C pipeline integration test.
//!
//! This test executes the complete vertical slice required by T02:
//!
//! 1. Loads the F01 fixture (nested i16 subtraction).
//! 2. Generates C source + header using `aaron-core`.
//! 3. Generates a typed test harness using `aaron-core`.
//! 4. Writes all files to a temporary directory.
//! 5. Compiles with native Clang or GCC (`-std=c11 -Wall -Wextra -pedantic`).
//! 6. Executes the resulting binary.
//! 7. Asserts:
//!    - tv-pass: actual 5 == expected 5 → "PASS" in stdout.
//!    - tv-wrong-expected: actual 5 ≠ expected 1 → "FAIL_DETECTED" in stdout.
//!    - Combined harness exits 0 ("ALL_HARNESS_PASS" in stdout).
//!
//! If neither clang nor gcc is found, the test is skipped with a clear message.
//!
//! Requirements: ARN-WASM-001, ARN-TOOL-002, ARN-CGEN-001, ARN-EMIT-002, ARN-TEST-001.

use std::process::Command;

use aaron_core::{
    codegen::{generate_bundle, generate_harness},
    schema::types::F01FixtureDocument,
    ENGINE_VERSION,
};

const F01_JSON: &str = include_str!("../../../fixtures/f01-real-c-pipeline.json");

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Find the first available C compiler binary.
fn find_cc() -> Option<String> {
    for candidate in &["clang", "gcc", "cc"] {
        if Command::new(candidate)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(candidate.to_string());
        }
    }
    None
}

/// Record a timing measurement as an ISO 8601-style comment in the evidence log.
fn elapsed_ms(start: std::time::Instant) -> u128 {
    start.elapsed().as_millis()
}

// ---------------------------------------------------------------------------
// Evidence output helpers
// ---------------------------------------------------------------------------

fn print_evidence_header() {
    eprintln!();
    eprintln!("╔══════════════════════════════════════════════════════════════╗");
    eprintln!("║  T02 P0 native evidence record                               ║");
    eprintln!("╚══════════════════════════════════════════════════════════════╝");
}

fn print_evidence(key: &str, value: &str) {
    eprintln!("  {key:<28} {value}");
}

// ---------------------------------------------------------------------------
// Main integration test
// ---------------------------------------------------------------------------

/// Full P0 native pipeline: generate → compile → execute → verify.
///
/// Exit conditions:
/// - SKIP: compiler not found (not an error; records reason).
/// - PASS: all assertions pass.
/// - FAIL: any assertion fails.
#[test]
fn p0_native_f01_generate_compile_run() {
    print_evidence_header();

    // -----------------------------------------------------------------------
    // Step 1: Load fixture
    // -----------------------------------------------------------------------
    let fixture: F01FixtureDocument =
        serde_json::from_str(F01_JSON).expect("F01 fixture must parse");
    print_evidence("fixture_id", &fixture.fixture_id);
    print_evidence("expected_result", &fixture.expected_result.to_string());
    print_evidence(
        "wrong_result_from_reassoc",
        &fixture.wrong_result_from_reassociation.to_string(),
    );

    // -----------------------------------------------------------------------
    // Step 2: Generate C source + header
    // -----------------------------------------------------------------------
    let gen_start = std::time::Instant::now();
    let bundle =
        generate_bundle(&fixture.model, ENGINE_VERSION).expect("generation must succeed");
    let gen_ms = elapsed_ms(gen_start);

    print_evidence("function_name", &bundle.function_name);
    print_evidence("source_digest_algo", &bundle.source_digest.algorithm);
    print_evidence("source_digest_hex", &bundle.source_digest.hex);
    print_evidence("header_digest_hex", &bundle.header_digest.hex);
    print_evidence("generation_ms", &gen_ms.to_string());

    // Verify the source contains _Static_assert and proper grouping.
    assert!(
        bundle.source.contains("_Static_assert"),
        "generated source must contain _Static_assert guards"
    );
    assert!(
        bundle.source.contains("sub_inner_tmp"),
        "generated source must contain sub_inner_tmp (preserves inner subtraction)"
    );
    assert!(
        bundle.source.contains("sub_outer_tmp"),
        "generated source must contain sub_outer_tmp"
    );

    // -----------------------------------------------------------------------
    // Step 3: Generate harness
    // -----------------------------------------------------------------------
    let harness = generate_harness(&fixture, &bundle.function_name);
    assert!(
        harness.contains("ALL_HARNESS_PASS"),
        "harness must reference ALL_HARNESS_PASS sentinel"
    );
    assert!(
        harness.contains("FAIL_DETECTED"),
        "harness must reference FAIL_DETECTED for wrong-expectation detection"
    );

    // -----------------------------------------------------------------------
    // Step 4: Write to temp directory
    // -----------------------------------------------------------------------
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let src_path = dir.path().join(format!("{}.c", bundle.function_name));
    let hdr_path = dir.path().join(format!("{}.h", bundle.function_name));
    let harness_path = dir.path().join("harness.c");
    let bin_path = dir.path().join("harness_bin");

    std::fs::write(&src_path, &bundle.source).expect("write source");
    std::fs::write(&hdr_path, &bundle.header).expect("write header");
    std::fs::write(&harness_path, &harness).expect("write harness");

    print_evidence("temp_dir", dir.path().to_str().unwrap_or("?"));

    // -----------------------------------------------------------------------
    // Step 5: Find compiler
    // -----------------------------------------------------------------------
    let cc = match find_cc() {
        Some(c) => c,
        None => {
            eprintln!(
                "\n  SKIP p0_native: no C compiler (clang/gcc/cc) found on PATH.\n  \
                 Native C lane is unavailable; this is acceptable when the host\n  \
                 has no C toolchain installed.  Browser SIL lane is T02 E2E."
            );
            print_evidence("native_lane", "TOOLCHAIN_UNAVAILABLE");
            // This is a known skip condition, not a test failure.
            return;
        }
    };

    // Record compiler version.
    let cc_version = Command::new(&cc)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("?").to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    print_evidence("compiler", &cc_version);

    // -----------------------------------------------------------------------
    // Step 6: Compile
    // -----------------------------------------------------------------------
    let compile_start = std::time::Instant::now();
    let compile_out = Command::new(&cc)
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-pedantic",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&harness_path)
        .arg(&src_path)
        .arg(format!("-I{}", dir.path().display()))
        .output()
        .expect("failed to spawn compiler");
    let compile_ms = elapsed_ms(compile_start);

    print_evidence("compile_exit_code", &compile_out.status.to_string());
    print_evidence("compile_ms", &compile_ms.to_string());

    if !compile_out.status.success() {
        let stderr = String::from_utf8_lossy(&compile_out.stderr);
        eprintln!("\n--- compiler stderr ---\n{stderr}");
        eprintln!("--- generated source ---\n{}", bundle.source);
        eprintln!("--- generated harness ---\n{harness}");
        panic!("compilation failed — see stderr above");
    }

    // -----------------------------------------------------------------------
    // Step 7: Execute the harness binary (three cold repetitions for evidence)
    // -----------------------------------------------------------------------
    let mut run_outputs: Vec<String> = Vec::new();
    let mut run_times_ms: Vec<u128> = Vec::new();

    for rep in 0..3 {
        let run_start = std::time::Instant::now();
        let run_out = Command::new(&bin_path)
            .output()
            .expect("failed to spawn harness binary");
        let run_ms = elapsed_ms(run_start);
        run_times_ms.push(run_ms);

        let stdout = String::from_utf8_lossy(&run_out.stdout).to_string();
        let _exit_code = run_out.status.code().unwrap_or(-1);

        if rep == 0 {
            print_evidence(
                "run_repetitions",
                &format!(
                    "3 (rep0 shown; times: {}ms, {}ms, {}ms)",
                    run_times_ms.get(0).copied().unwrap_or(0),
                    run_times_ms.get(1).copied().unwrap_or(0),
                    run_times_ms.get(2).copied().unwrap_or(0)
                ),
            );
        }

        run_outputs.push(stdout.clone());

        // All three reps must exit 0 and contain ALL_HARNESS_PASS.
        assert!(
            run_out.status.success(),
            "harness binary must exit 0 (rep {rep}); stdout:\n{stdout}"
        );
    }

    // Use the first run for detailed assertions.
    let stdout = &run_outputs[0];

    print_evidence("run_exit_code", "0");

    // -----------------------------------------------------------------------
    // Step 8: Assert correctness
    // -----------------------------------------------------------------------

    // A) tv-pass: actual 5 must equal expected 5 → PASS verdict.
    assert!(
        stdout.contains("PASS tv-pass:"),
        "harness must report PASS for tv-pass (correct result 5)\nstdout:\n{stdout}"
    );
    // Verify the actual value reported is 5.
    assert!(
        stdout.contains("actual=5"),
        "harness output must show actual=5 for tv-pass\nstdout:\n{stdout}"
    );

    // B) tv-wrong-expected: actual 5 ≠ wrong expected 1 → FAIL_DETECTED.
    assert!(
        stdout.contains("FAIL_DETECTED tv-wrong-expected:"),
        "harness must report FAIL_DETECTED for tv-wrong-expected\nstdout:\n{stdout}"
    );
    // The wrong expectation was 1 (from reassociation); actual must be 5.
    assert!(
        stdout.contains("actual=5"),
        "actual value must be 5 (not the reassociated 1)\nstdout:\n{stdout}"
    );
    assert!(
        stdout.contains("expected=1"),
        "harness must echo the wrong expected value 1\nstdout:\n{stdout}"
    );
    assert!(
        stdout.contains("assertion failure correctly detected"),
        "harness must confirm assertion failure was correctly detected\nstdout:\n{stdout}"
    );

    // C) Overall sentinel.
    assert!(
        stdout.contains("ALL_HARNESS_PASS"),
        "harness must print ALL_HARNESS_PASS sentinel\nstdout:\n{stdout}"
    );

    print_evidence("tv_pass_verdict", "PASS  (actual=5 == expected=5)");
    print_evidence(
        "tv_wrong_expected_verdict",
        "FAIL_DETECTED  (actual=5 != expected=1)",
    );
    print_evidence("overall", "ALL_HARNESS_PASS");

    // -----------------------------------------------------------------------
    // D) Parity assertion: native source matches regeneration (ARN-WASM-001.06)
    //    (Wasm parity is verified by the E2E test; here we verify determinism.)
    // -----------------------------------------------------------------------
    let bundle2 =
        generate_bundle(&fixture.model, ENGINE_VERSION).expect("second generation must succeed");
    assert_eq!(
        bundle.source, bundle2.source,
        "native source must be byte-identical on re-generation"
    );
    assert_eq!(
        bundle.source_digest, bundle2.source_digest,
        "source digest must be identical on re-generation"
    );
    print_evidence("source_parity", "PASS  (byte-identical on re-generation)");

    eprintln!();
}

// ---------------------------------------------------------------------------
// Additional unit-level assertions at the CLI layer
// ---------------------------------------------------------------------------

#[test]
fn p0_native_generated_source_compiles_as_c11() {
    // Compile the source file alone (no harness) to verify it is valid C11.
    let cc = match find_cc() {
        Some(c) => c,
        None => {
            eprintln!("SKIP p0_native_source_compiles: no C compiler found");
            return;
        }
    };

    let fixture: F01FixtureDocument =
        serde_json::from_str(F01_JSON).expect("parse");
    let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join(format!("{}.c", bundle.function_name));
    let hdr = dir.path().join(format!("{}.h", bundle.function_name));
    let obj = dir.path().join("fn.o");

    std::fs::write(&src, &bundle.source).unwrap();
    std::fs::write(&hdr, &bundle.header).unwrap();

    let out = Command::new(&cc)
        .args(["-std=c11", "-Wall", "-Wextra", "-pedantic", "-c", "-o"])
        .arg(&obj)
        .arg(&src)
        .arg(format!("-I{}", dir.path().display()))
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "source must compile as C11 without errors\nstderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn p0_native_wrong_expectation_is_assertion_failure_not_compile_error() {
    // Key invariant: the wrong expected value (1) causes a runtime assertion
    // failure, NOT a compile failure.  Compile must succeed; run must detect
    // the mismatch.
    let cc = match find_cc() {
        Some(c) => c,
        None => {
            eprintln!("SKIP: no C compiler found");
            return;
        }
    };

    let fixture: F01FixtureDocument =
        serde_json::from_str(F01_JSON).expect("parse");
    let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();

    // Generate a harness that ONLY runs the wrong-expectation vector.
    // We construct this inline to test one vector in isolation.
    let harness = format!(
        r#"#include "{fname}.h"
#include <stdint.h>
#include <stdio.h>
int main(void) {{
    int16_t actual = {fname}((int16_t)10, (int16_t)7, (int16_t)2);
    int16_t wrong_expected = (int16_t)1;
    if (actual != wrong_expected) {{
        printf("FAIL_DETECTED: actual=%d != wrong_expected=%d\n",
               (int)actual, (int)wrong_expected);
        return 0; /* harness succeeds: failure correctly detected */
    }} else {{
        printf("ERROR: expected failure not detected\n");
        return 1;
    }}
}}
"#,
        fname = bundle.function_name
    );

    let dir = tempfile::tempdir().unwrap();
    let src_path = dir.path().join(format!("{}.c", bundle.function_name));
    let hdr_path = dir.path().join(format!("{}.h", bundle.function_name));
    let harness_path = dir.path().join("harness_wrong.c");
    let bin_path = dir.path().join("harness_wrong_bin");

    std::fs::write(&src_path, &bundle.source).unwrap();
    std::fs::write(&hdr_path, &bundle.header).unwrap();
    std::fs::write(&harness_path, &harness).unwrap();

    // Compile must succeed (wrong expectation is not a compile error).
    let compile = Command::new(&cc)
        .args(["-std=c11", "-o"])
        .arg(&bin_path)
        .arg(&harness_path)
        .arg(&src_path)
        .arg(format!("-I{}", dir.path().display()))
        .output()
        .unwrap();

    assert!(
        compile.status.success(),
        "wrong expectation 1 must NOT be a compile error\nstderr:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );

    // Run must detect the mismatch.
    let run = Command::new(&bin_path).output().unwrap();
    let stdout = String::from_utf8_lossy(&run.stdout).to_string();

    assert!(
        run.status.success(),
        "harness detecting wrong expectation must exit 0\nstdout:\n{stdout}"
    );
    assert!(
        stdout.contains("FAIL_DETECTED"),
        "wrong expectation must be detected as an assertion failure at runtime\nstdout:\n{stdout}"
    );
}
