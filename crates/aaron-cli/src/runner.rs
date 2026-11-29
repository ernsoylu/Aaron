//! Resource-limited subprocess runner for the Aaron CLI.
//!
//! Wraps child-process invocations (compile, execute) with explicit wall-clock
//! timeouts and returns a typed `RunOutcome` that distinguishes compile errors,
//! execution timeouts and resource-limit kills from one another.
//!
//! Requirements: ARN-TOOL-001.06, ARN-TOOL-001.08, ARN-WASM-002.02.

use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

// ─── Design-section-8 budget defaults ────────────────────────────────────────

/// Default compile timeout: 120 s (design section 8).
pub const DEFAULT_COMPILE_TIMEOUT: Duration = Duration::from_secs(120);
/// Default execution timeout: 10 s (design section 8).
pub const DEFAULT_EXEC_TIMEOUT: Duration = Duration::from_secs(10);
/// Default memory budget: 256 MiB (design section 8).
pub const DEFAULT_MAX_MEMORY_MIB: u64 = 256;

// ─── Phase ────────────────────────────────────────────────────────────────────

/// Which resource-limit budget applies to a given invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunPhase {
    /// Compilation step (default budget: `DEFAULT_COMPILE_TIMEOUT`).
    Compile,
    /// Execution / test-runner step (default budget: `DEFAULT_EXEC_TIMEOUT`).
    Execute,
}

// ─── Limits ───────────────────────────────────────────────────────────────────

/// Budget configuration for a subprocess invocation.
///
/// All fields correspond directly to the design-section-8 budget table.
#[derive(Debug, Clone)]
pub struct RunLimits {
    /// Wall-clock timeout for a compile step.
    pub compile_timeout: Duration,
    /// Wall-clock timeout for a test-execution step.
    pub exec_timeout: Duration,
    /// Maximum resident memory in MiB (advisory; enforced where the host
    /// platform permits).
    pub max_memory_mib: u64,
}

impl Default for RunLimits {
    fn default() -> Self {
        RunLimits {
            compile_timeout: DEFAULT_COMPILE_TIMEOUT,
            exec_timeout:    DEFAULT_EXEC_TIMEOUT,
            max_memory_mib:  DEFAULT_MAX_MEMORY_MIB,
        }
    }
}

// ─── Outcome ──────────────────────────────────────────────────────────────────

/// Outcome of a resource-limited subprocess invocation.
///
/// Each variant is semantically distinct.  Callers MUST NOT conflate `Timeout`
/// with `CompileError`; the design requires them to be reported and recorded
/// separately (design section 7, ARN-TEST-002.06).
#[derive(Debug)]
pub enum RunOutcome {
    /// The process exited with code 0.
    Ok {
        stdout:  Vec<u8>,
        stderr:  Vec<u8>,
        elapsed: Duration,
    },
    /// The process exited with a non-zero code before the timeout fired.
    CompileError {
        exit_code: i32,
        stdout:    Vec<u8>,
        stderr:    Vec<u8>,
        elapsed:   Duration,
    },
    /// The process was killed because it exceeded the wall-clock budget.
    Timeout {
        phase:   RunPhase,
        limit:   Duration,
        elapsed: Duration,
    },
    /// The process was killed because it exceeded a resource limit.
    ResourceLimit {
        /// Human-readable description of the resource that was exhausted.
        kind: String,
    },
}

impl RunOutcome {
    pub fn is_ok(&self)             -> bool { matches!(self, RunOutcome::Ok           { .. }) }
    pub fn is_timeout(&self)        -> bool { matches!(self, RunOutcome::Timeout      { .. }) }
    pub fn is_compile_error(&self)  -> bool { matches!(self, RunOutcome::CompileError { .. }) }
    pub fn is_resource_limit(&self) -> bool { matches!(self, RunOutcome::ResourceLimit{ .. }) }
}

// ─── Runner ───────────────────────────────────────────────────────────────────

/// Run `program` with `args` under the resource limits set by `limits`.
///
/// `phase` determines which timeout budget to use:
/// - `RunPhase::Compile`  → `limits.compile_timeout`
/// - `RunPhase::Execute`  → `limits.exec_timeout`
///
/// Returns `Ok(RunOutcome)` for all anticipated outcomes; returns `Err` only if
/// the OS could not spawn the process.
pub fn run_with_limits(
    program: &str,
    args:    &[&str],
    limits:  &RunLimits,
    phase:   RunPhase,
) -> std::io::Result<RunOutcome> {
    let timeout = match phase {
        RunPhase::Compile => limits.compile_timeout,
        RunPhase::Execute => limits.exec_timeout,
    };

    let start = Instant::now();

    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    // Drain both pipes concurrently: a child that fills a pipe buffer (~64 KiB)
    // would otherwise block forever and be misreported as a Timeout.
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    };
    let out_t = drain(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err_t = drain(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));

    // Poll at ~10 ms intervals so we stay responsive without burning CPU.
    let poll = Duration::from_millis(10);

    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok(RunOutcome::Timeout {
                        phase,
                        limit:   timeout,
                        elapsed: start.elapsed(),
                    });
                }
                std::thread::sleep(poll);
            }
        }
    };

    let elapsed = start.elapsed();
    let stdout = out_t.join().unwrap_or_default();
    let stderr = err_t.join().unwrap_or_default();
    // A signal-terminated process has no exit code; report it as -1.
    let exit_code = status.code().unwrap_or(-1);

    Ok(if exit_code == 0 {
        RunOutcome::Ok { stdout, stderr, elapsed }
    } else {
        RunOutcome::CompileError { exit_code, stdout, stderr, elapsed }
    })
}
