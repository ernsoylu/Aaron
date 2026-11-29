//! Replay integration test — T10.
//!
//! Covers fixture F12 (interface/harness export) and F16 (headless parity).
//!
//! This test:
//! 1. Generates `out/fan-latch` (cmake project) using the same library code
//!    as the documented CLI — required by the check sequence that follows.
//! 2. Validates `fixtures/p1/fan-latch.aaron` → exit 0.
//! 3. Runs `test --backend native` and verifies canonical verdicts.
//! 4. Verifies exit code 1 for a wrong expected value.
//! 5. Verifies exit code 2 for a malformed project.
//! 6. Verifies exit code 2 for an empty test suite.
//! 7. Verifies `report` renders without re-executing (always exit 0).
//!
//! Requirements: ARN-HEAD-001, ARN-TEST-005, ARN-CGEN-001, ARN-TRACE-001.

use std::path::PathBuf;
use aaron_cli::{cmd_generate, cmd_report, cmd_test, cmd_validate};

/// Resolve the workspace root from CARGO_MANIFEST_DIR (crates/aaron-cli).
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn replay_f12_f16_fan_latch() {
    let root    = workspace_root();
    let fixture = root.join("fixtures/p1/fan-latch.aaron");
    let out_dir = root.join("out/fan-latch");

    assert!(fixture.exists(), "fixture must exist: {}", fixture.display());

    // ── Step 1: Generate cmake export ────────────────────────────────────────
    // This is what the subsequent `cmake -S out/fan-latch` check command uses.
    let rc = cmd_generate(&fixture, &out_dir, /*cmake=*/ true);
    assert_eq!(rc, 0, "generate --cmake must exit 0");

    // Verify required cmake project structure (F12)
    assert!(
        out_dir.join("CMakeLists.txt").exists(),
        "CMakeLists.txt must be generated"
    );
    assert!(
        out_dir.join("src/FanLatch.c").exists(),
        "src/FanLatch.c must be generated"
    );
    assert!(
        out_dir.join("include/FanLatch.h").exists(),
        "include/FanLatch.h must be generated"
    );
    assert!(
        out_dir.join("harness/FanLatch_test.c").exists(),
        "harness/FanLatch_test.c must be generated"
    );
    assert!(
        out_dir.join("README.md").exists(),
        "README.md must be generated"
    );

    // Verify the test driver contains the F13 expected values
    let driver = std::fs::read_to_string(out_dir.join("harness/FanLatch_test.c"))
        .expect("read test driver");
    assert!(
        driver.contains("100"),
        "test driver must reference expected value 100"
    );
    assert!(
        driver.contains("FanLatch_Init"),
        "test driver must call FanLatch_Init"
    );
    assert!(
        driver.contains("FanLatch_Step"),
        "test driver must call FanLatch_Step"
    );

    // ── Step 2: Validate project ──────────────────────────────────────────────
    let rc = cmd_validate(&fixture);
    assert_eq!(rc, 0, "validate must exit 0 for a valid project (F16)");

    // ── Step 3: Run test --backend native ─────────────────────────────────────
    let result_path = out_dir.join("test-result.json");
    let rc_native = cmd_test(&fixture, "native", Some(&result_path), "json");

    if rc_native == 2 {
        // No C compiler available — record and skip F16 native checks.
        // The cmake check commands that follow will verify the C path.
        eprintln!(
            "SKIP replay native checks: no C compiler available \
             (toolchain_unavailable). cmake/ctest check required separately."
        );
        // Still verify report works on the JSON file (if it was written).
        if result_path.exists() {
            let rc_report = cmd_report(&result_path, "human");
            assert_eq!(rc_report, 0, "report must exit 0 (F16)");
        }
        return;
    }

    assert_eq!(rc_native, 0, "test --backend native must exit 0 for passing tests (F16)");

    // ── Step 4: Verify canonical JSON verdicts ────────────────────────────────
    assert!(result_path.exists(), "result JSON must be written");
    let json_str = std::fs::read_to_string(&result_path).expect("read result");
    let json: serde_json::Value = serde_json::from_str(&json_str).expect("parse result JSON");

    assert_eq!(
        json["overall"].as_str().unwrap_or(""),
        "complete_pass",
        "overall verdict must be complete_pass for FanLatch F13"
    );
    assert_eq!(
        json["backend"].as_str().unwrap_or(""),
        "native",
        "backend must be 'native'"
    );

    let verdicts = json["verdicts"].as_array().expect("verdicts array");
    assert!(!verdicts.is_empty(), "must have at least one verdict");

    let v0 = &verdicts[0];
    assert_eq!(
        v0["assessment"].as_str().unwrap_or(""),
        "pass",
        "case-f13 must pass"
    );
    assert_eq!(
        v0["total_assessed"].as_u64().unwrap_or(0),
        7,
        "7 assertions must be assessed (ticks 0–6)"
    );

    // ── Step 5: Exit code 1 for wrong expected value ──────────────────────────
    // Modify the fixture in memory: change tick-3 expected from 0 to 100.
    let wrong_fixture_path = out_dir.join("fan-latch-wrong.aaron");
    let fixture_text = std::fs::read_to_string(&fixture).expect("read fixture");
    // The correct expected at tick 3 is 0; replace it with 100 at tick "3"
    // The JSON has: {"tick": "3", "value": 0}  (in expectations for port-swd-out)
    // We need to find and replace ONLY the expectation entry for tick 3.
    // Simple approach: replace the first occurrence of '"tick": "3", "value": 0'
    // in the expectations section.
    let wrong_text = fixture_text.replacen(
        r#"{"tick": "3", "value": 0}"#,
        r#"{"tick": "3", "value": 100}"#,
        1,
    );
    std::fs::write(&wrong_fixture_path, &wrong_text).expect("write wrong fixture");

    let rc_fail = cmd_test(&wrong_fixture_path, "native", None, "json");
    assert_eq!(
        rc_fail, 1,
        "wrong expected at tick 3 must exit 1 (assertion failure) (F16)"
    );
    std::fs::remove_file(&wrong_fixture_path).ok();

    // ── Step 6: Exit code 2 for malformed project ─────────────────────────────
    let malformed_path = out_dir.join("malformed.aaron");
    std::fs::write(&malformed_path, r#"{"not_a_project": true}"#)
        .expect("write malformed");
    let rc_malformed = cmd_validate(&malformed_path);
    assert_eq!(
        rc_malformed, 2,
        "malformed project must exit 2 (F16)"
    );
    std::fs::remove_file(&malformed_path).ok();

    // ── Step 7: Exit code 2 for empty test suite ─────────────────────────────
    let empty_suite_path = out_dir.join("fan-latch-empty-suite.aaron");
    // Build a valid project with an empty test_suites array
    let doc: serde_json::Value = serde_json::from_str(&fixture_text).expect("parse");
    let mut empty_doc = doc.clone();
    empty_doc["test_suites"] = serde_json::json!([]);
    std::fs::write(
        &empty_suite_path,
        serde_json::to_string_pretty(&empty_doc).unwrap(),
    )
    .expect("write empty-suite fixture");

    let rc_empty = cmd_test(&empty_suite_path, "native", None, "json");
    assert_eq!(rc_empty, 2, "empty suite must exit 2 (no cases) (F16)");
    std::fs::remove_file(&empty_suite_path).ok();

    // ── Step 8: report renders stored JSON without re-executing ───────────────
    let rc_report_json  = cmd_report(&result_path, "json");
    let rc_report_human = cmd_report(&result_path, "human");
    let rc_report_junit = cmd_report(&result_path, "junit");
    assert_eq!(rc_report_json,  0, "report --format json must exit 0 (F16)");
    assert_eq!(rc_report_human, 0, "report --format human must exit 0 (F16)");
    assert_eq!(rc_report_junit, 0, "report --format junit must exit 0 (F16)");

    eprintln!("replay_f12_f16_fan_latch: all checks passed.");
}
