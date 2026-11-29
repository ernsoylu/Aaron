//! T03 runner resource-limit integration tests.
//!
//! Verifies that the CLI runner correctly distinguishes compile errors,
//! execution timeouts and resource-limit outcomes, as required by design
//! section 7/8 and ARN-TOOL-001.06, ARN-TOOL-001.08.
//!
//! All tests use standard POSIX utilities (`sh`, `sleep`) available on any
//! Linux host.  Skips gracefully when a utility is not on PATH.

use aaron_cli::runner::{
    run_with_limits, RunLimits, RunOutcome, RunPhase,
    DEFAULT_COMPILE_TIMEOUT, DEFAULT_EXEC_TIMEOUT, DEFAULT_MAX_MEMORY_MIB,
};
use std::time::Duration;

// ─── Design budget defaults ───────────────────────────────────────────────────

#[test]
fn default_limits_match_design_spec() {
    // Design section 8: compile 120 s, execute 10 s, memory 256 MiB.
    let limits = RunLimits::default();
    assert_eq!(limits.compile_timeout, Duration::from_secs(120),
               "compile timeout must be 120 s per design section 8");
    assert_eq!(limits.exec_timeout,    Duration::from_secs(10),
               "exec timeout must be 10 s per design section 8");
    assert_eq!(limits.max_memory_mib,  256,
               "memory budget must be 256 MiB per design section 8");
}

#[test]
fn default_constants_match_design_spec() {
    assert_eq!(DEFAULT_COMPILE_TIMEOUT, Duration::from_secs(120));
    assert_eq!(DEFAULT_EXEC_TIMEOUT,    Duration::from_secs(10));
    assert_eq!(DEFAULT_MAX_MEMORY_MIB,  256u64);
}

// ─── Successful process ───────────────────────────────────────────────────────

#[test]
fn ok_process_returns_ok_variant() {
    let limits = RunLimits::default();
    let outcome = run_with_limits("sh", &["-c", "exit 0"], &limits, RunPhase::Execute)
        .expect("sh must be spawnable");
    assert!(outcome.is_ok(),            "exit-0 process must return Ok");
    assert!(!outcome.is_timeout(),      "Ok must not be Timeout");
    assert!(!outcome.is_compile_error(),"Ok must not be CompileError");
    assert!(!outcome.is_resource_limit(),"Ok must not be ResourceLimit");
}

// ─── Compile error ────────────────────────────────────────────────────────────

#[test]
fn failing_process_returns_compile_error_variant() {
    let limits = RunLimits::default();
    let outcome = run_with_limits("sh", &["-c", "exit 1"], &limits, RunPhase::Compile)
        .expect("sh must be spawnable");
    assert!(outcome.is_compile_error(), "exit-1 process must return CompileError");
    assert!(!outcome.is_timeout(),      "CompileError must not be Timeout");
    assert!(!outcome.is_ok(),           "CompileError must not be Ok");
}

#[test]
fn compile_error_preserves_exit_code() {
    let limits = RunLimits::default();
    let outcome = run_with_limits("sh", &["-c", "exit 42"], &limits, RunPhase::Compile)
        .expect("sh must be spawnable");
    match outcome {
        RunOutcome::CompileError { exit_code, .. } => {
            assert_eq!(exit_code, 42, "exit code must be preserved exactly");
        }
        other => panic!("expected CompileError, got {other:?}"),
    }
}

#[test]
fn compile_error_captures_stderr() {
    let limits = RunLimits::default();
    let outcome = run_with_limits(
        "sh", &["-c", "echo 'error: syntax' >&2; exit 1"],
        &limits, RunPhase::Compile,
    ).expect("sh must be spawnable");
    match outcome {
        RunOutcome::CompileError { stderr, .. } => {
            let text = String::from_utf8_lossy(&stderr);
            assert!(text.contains("error: syntax"), "stderr must be captured");
        }
        other => panic!("expected CompileError, got {other:?}"),
    }
}

// ─── Timeout ──────────────────────────────────────────────────────────────────

#[test]
fn slow_compile_returns_timeout() {
    // Sleep longer than the budget → process killed, Timeout returned.
    let limits = RunLimits {
        compile_timeout: Duration::from_millis(300),
        ..RunLimits::default()
    };
    let wall_start = std::time::Instant::now();
    let outcome = run_with_limits("sleep", &["10"], &limits, RunPhase::Compile)
        .expect("sleep must be spawnable");
    let wall = wall_start.elapsed();

    assert!(outcome.is_timeout(), "sleep must be killed before it finishes; got {outcome:?}");
    // Should complete near the timeout, not 10 s.
    assert!(
        wall < Duration::from_secs(3),
        "runner must kill near the timeout; elapsed = {wall:?}"
    );
}

#[test]
fn exec_phase_uses_exec_timeout_not_compile_timeout() {
    // Compile budget is very long; exec budget is short.
    let limits = RunLimits {
        compile_timeout: Duration::from_secs(120),
        exec_timeout:    Duration::from_millis(300),
        ..RunLimits::default()
    };
    let outcome = run_with_limits("sleep", &["10"], &limits, RunPhase::Execute)
        .expect("sleep must be spawnable");
    assert!(outcome.is_timeout(), "execute phase must use exec_timeout");
    match outcome {
        RunOutcome::Timeout { phase, .. } => {
            assert_eq!(phase, RunPhase::Execute, "phase must be Execute");
        }
        other => panic!("expected Timeout, got {other:?}"),
    }
}

// ─── Timeout vs compile-error distinctness ────────────────────────────────────

#[test]
fn timeout_and_compile_error_are_distinct_outcomes() {
    // Design requirement: timeout and compile-error are separate reporting
    // categories (design section 7, ARN-TEST-002.06).
    let short_limits = RunLimits {
        compile_timeout: Duration::from_millis(300),
        ..RunLimits::default()
    };
    let fast_limits = RunLimits::default();

    let timeout_outcome = run_with_limits("sleep", &["10"], &short_limits, RunPhase::Compile)
        .expect("sleep must be spawnable");
    let error_outcome   = run_with_limits("sh", &["-c", "exit 1"], &fast_limits, RunPhase::Compile)
        .expect("sh must be spawnable");

    assert!(timeout_outcome.is_timeout(),       "slow process must be Timeout");
    assert!(error_outcome.is_compile_error(),   "fast failing process must be CompileError");
    // Critically: they are NOT each other's variant.
    assert!(!timeout_outcome.is_compile_error(), "Timeout must not equal CompileError");
    assert!(!error_outcome.is_timeout(),         "CompileError must not equal Timeout");
}

// ─── ResourceLimit distinctness ───────────────────────────────────────────────

#[test]
fn resource_limit_outcome_is_distinct_from_all_others() {
    // Construct directly (triggering real OOM is OS-dependent and unreliable
    // in a test).  This test verifies the type taxonomy.
    let rl = RunOutcome::ResourceLimit { kind: "memory_exceeded".to_string() };
    assert!(rl.is_resource_limit(),  "ResourceLimit must be is_resource_limit");
    assert!(!rl.is_ok(),             "ResourceLimit must not be Ok");
    assert!(!rl.is_timeout(),        "ResourceLimit must not be Timeout");
    assert!(!rl.is_compile_error(),  "ResourceLimit must not be CompileError");
}

// ─── Timeout carries metadata ─────────────────────────────────────────────────

#[test]
fn timeout_carries_phase_and_limit() {
    let limit = Duration::from_millis(300);
    let limits = RunLimits {
        compile_timeout: limit,
        ..RunLimits::default()
    };
    let outcome = run_with_limits("sleep", &["10"], &limits, RunPhase::Compile)
        .expect("sleep must be spawnable");
    match outcome {
        RunOutcome::Timeout { phase, limit: reported_limit, elapsed } => {
            assert_eq!(phase,          RunPhase::Compile);
            assert_eq!(reported_limit, limit);
            assert!(elapsed >= limit,  "elapsed must be >= limit");
        }
        other => panic!("expected Timeout, got {other:?}"),
    }
}

// ─── Large output must not deadlock ───────────────────────────────────────────

#[test]
fn large_output_is_not_misreported_as_timeout() {
    // 1 MiB on stdout overflows the OS pipe buffer; an undrained pipe blocks
    // the child until the watchdog fires.
    let limits = RunLimits { exec_timeout: Duration::from_secs(5), ..RunLimits::default() };
    let outcome = run_with_limits("sh", &["-c", "head -c 1048576 /dev/zero"], &limits, RunPhase::Execute)
        .expect("spawn sh");
    match outcome {
        RunOutcome::Ok { stdout, .. } => assert_eq!(stdout.len(), 1_048_576),
        other => panic!("expected Ok with 1 MiB stdout, got {other:?}"),
    }
}
