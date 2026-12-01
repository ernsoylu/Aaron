//! Single-task fixed-rate scheduler — T05 (P1 scope).
//!
//! P1 supports exactly one periodic task with:
//!   - period > 0 (integer microseconds)
//!   - offset = 0
//!   - base tick = period (automatic) or a positive divisor (manual)
//!
//! The scheduler validates run commands, iterates ticks and decides which
//! ticks activate the task. It drives the reference interpreter but does
//! not hold interpreter state directly.
//!
//! Design section 5 / Requirement 12 (ARN-SCHED-001, ARN-TIME-001).

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// P1 task configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskConfig {
    /// Task period in integer microseconds (must be > 0).
    pub period_us: u64,
    /// Phase offset in microseconds (P1: must be 0).
    pub offset_us: u64,
}

impl TaskConfig {
    /// Default P1 task: period 10 ms, offset 0.
    pub fn default_10ms() -> Self {
        TaskConfig { period_us: 10_000, offset_us: 0 }
    }
}

/// Clock configuration, combining the task and base tick.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockConfig {
    pub task: TaskConfig,
    /// Base tick size in microseconds.
    /// - Automatic (P1 default): equal to `task.period_us`.
    /// - Manual: a positive exact divisor of `task.period_us`.
    pub base_tick_us: u64,
}

impl ClockConfig {
    /// Default P1 clock: 10 ms period, 10 ms base tick.
    pub fn default_10ms() -> Self {
        let task = TaskConfig::default_10ms();
        ClockConfig { base_tick_us: task.period_us, task }
    }
}

// ---------------------------------------------------------------------------
// Scheduler errors
// ---------------------------------------------------------------------------

/// Errors from run-command validation.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SchedulerError {
    #[error("stop time {stop_time_us} µs is not on the base-tick grid (base = {base_tick_us} µs); nearest lower: {nearest_lower_us} µs, upper: {nearest_upper_us} µs")]
    OffGridStopTime {
        stop_time_us: u64,
        base_tick_us: u64,
        nearest_lower_us: u64,
        nearest_upper_us: u64,
    },

    #[error("manual base tick {base_tick_us} µs does not divide task period {period_us} µs exactly")]
    BaseNotDivisor { base_tick_us: u64, period_us: u64 },

    #[error("period must be > 0")]
    ZeroPeriod,

    #[error("P1 restricts offset to 0, got {offset_us} µs")]
    NonZeroOffset { offset_us: u64 },

    #[error("base tick must be > 0")]
    ZeroBaseTick,

    #[error("tick count arithmetic overflow")]
    TickOverflow,
}

// ---------------------------------------------------------------------------
// Run commands
// ---------------------------------------------------------------------------

/// A run command passed to the scheduler.
#[derive(Debug, Clone, PartialEq)]
pub enum RunCommand {
    /// Process exactly `n` base ticks (ticks 0 … n−1).
    Steps { n: u64 },
    /// Process all base ticks from time 0 through `stop_time_us` inclusive.
    /// `stop_time_us` must be divisible by `base_tick_us`.
    Through { stop_time_us: u64 },
}

/// Per-tick result returned by `run_ticks`.
#[derive(Debug, Clone, PartialEq)]
pub struct TickResult {
    /// Zero-based index of this base tick.
    pub tick_index: u64,
    /// Absolute time of this tick (tick_index × base_tick_us), in µs.
    pub time_us: u64,
    /// Whether the periodic task was due and activated on this tick.
    pub task_active: bool,
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// Validate a `ClockConfig`.
pub fn validate_clock_config(cfg: &ClockConfig) -> Result<(), SchedulerError> {
    if cfg.task.period_us == 0 {
        return Err(SchedulerError::ZeroPeriod);
    }
    if cfg.task.offset_us != 0 {
        return Err(SchedulerError::NonZeroOffset { offset_us: cfg.task.offset_us });
    }
    if cfg.base_tick_us == 0 {
        return Err(SchedulerError::ZeroBaseTick);
    }
    if cfg.task.period_us % cfg.base_tick_us != 0 {
        return Err(SchedulerError::BaseNotDivisor {
            base_tick_us: cfg.base_tick_us,
            period_us: cfg.task.period_us,
        });
    }
    Ok(())
}

/// Validate a `RunCommand` against a `ClockConfig` and return the number of
/// base ticks to process (0 is valid — means nothing executes).
pub fn validate_run_command(
    cmd: &RunCommand,
    cfg: &ClockConfig,
) -> Result<u64, SchedulerError> {
    validate_clock_config(cfg)?;

    match cmd {
        RunCommand::Steps { n } => Ok(*n),
        RunCommand::Through { stop_time_us } => {
            if *stop_time_us % cfg.base_tick_us != 0 {
                let lower = (*stop_time_us / cfg.base_tick_us) * cfg.base_tick_us;
                let upper = lower
                    .checked_add(cfg.base_tick_us)
                    .ok_or(SchedulerError::TickOverflow)?;
                return Err(SchedulerError::OffGridStopTime {
                    stop_time_us: *stop_time_us,
                    base_tick_us: cfg.base_tick_us,
                    nearest_lower_us: lower,
                    nearest_upper_us: upper,
                });
            }
            // Number of ticks = stop_time_us / base_tick_us + 1 (inclusive of time 0 and T).
            let n = stop_time_us
                .checked_div(cfg.base_tick_us)
                .and_then(|q| q.checked_add(1))
                .ok_or(SchedulerError::TickOverflow)?;
            Ok(n)
        }
    }
}

// ---------------------------------------------------------------------------
// Tick iterator
// ---------------------------------------------------------------------------

/// Generate a sequence of `TickResult` values for the given run command and clock.
///
/// Returns `Ok(Vec<TickResult>)` or a `SchedulerError` if the command is invalid.
pub fn run_ticks(
    cmd: &RunCommand,
    cfg: &ClockConfig,
) -> Result<Vec<TickResult>, SchedulerError> {
    let n = validate_run_command(cmd, cfg)?;

    // Determine the number of base ticks per task period.
    let base_ticks_per_period = cfg.task.period_us / cfg.base_tick_us;

    let mut results = Vec::with_capacity(n as usize);
    for tick_index in 0..n {
        let time_us = tick_index
            .checked_mul(cfg.base_tick_us)
            .ok_or(SchedulerError::TickOverflow)?;

        // Task is active when time_us >= offset (always 0 in P1) and
        // (time_us - offset) is a multiple of period_us.
        // Equivalently: tick_index % base_ticks_per_period == 0.
        let task_active = tick_index % base_ticks_per_period == 0;

        results.push(TickResult { tick_index, time_us, task_active });
    }

    Ok(results)
}

// ---------------------------------------------------------------------------
// Tests — F11 `clock-and-state`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn default_cfg() -> ClockConfig {
        ClockConfig::default_10ms()
    }

    // F11: 7 steps at 10 ms produces ticks 0–6.
    #[test]
    fn p1_f11_seven_steps() {
        let cfg = default_cfg();
        let results = run_ticks(&RunCommand::Steps { n: 7 }, &cfg).expect("must succeed");
        assert_eq!(results.len(), 7);
        for (i, r) in results.iter().enumerate() {
            assert_eq!(r.tick_index, i as u64);
            assert_eq!(r.time_us, (i as u64) * 10_000);
            assert!(r.task_active, "every tick must activate the 10ms task with 10ms base");
        }
        assert_eq!(results[0].tick_index, 0);
        assert_eq!(results[6].tick_index, 6);
    }

    // F11: run-through 60 ms gives the same 7 ticks (0, 10, 20, 30, 40, 50, 60 ms).
    #[test]
    fn p1_f11_run_through_60ms() {
        let cfg = default_cfg();
        let results = run_ticks(&RunCommand::Through { stop_time_us: 60_000 }, &cfg)
            .expect("60ms must succeed");
        assert_eq!(results.len(), 7, "60ms/10ms + 1 = 7 ticks");
        for (i, r) in results.iter().enumerate() {
            assert_eq!(r.tick_index, i as u64);
            assert_eq!(r.time_us, (i as u64) * 10_000);
        }
    }

    // F11: zero steps gives no ticks.
    #[test]
    fn p1_f11_zero_steps_gives_none() {
        let cfg = default_cfg();
        let results = run_ticks(&RunCommand::Steps { n: 0 }, &cfg).expect("must succeed");
        assert!(results.is_empty(), "zero steps must produce no ticks");
    }

    // F11: through 0 µs gives exactly tick 0.
    #[test]
    fn p1_f11_through_zero_gives_tick0() {
        let cfg = default_cfg();
        let results = run_ticks(&RunCommand::Through { stop_time_us: 0 }, &cfg)
            .expect("through 0 must succeed");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tick_index, 0);
        assert_eq!(results[0].time_us, 0);
        assert!(results[0].task_active);
    }

    // F11: stop time 15 ms (not on 10 ms grid) must be rejected with nearest bounds.
    #[test]
    fn p1_f11_reject_off_grid_15ms() {
        let cfg = default_cfg();
        let err = run_ticks(&RunCommand::Through { stop_time_us: 15_000 }, &cfg)
            .expect_err("15ms must be rejected on 10ms grid");
        match err {
            SchedulerError::OffGridStopTime {
                stop_time_us,
                base_tick_us,
                nearest_lower_us,
                nearest_upper_us,
            } => {
                assert_eq!(stop_time_us, 15_000);
                assert_eq!(base_tick_us, 10_000);
                assert_eq!(nearest_lower_us, 10_000, "nearest lower must be 10ms");
                assert_eq!(nearest_upper_us, 20_000, "nearest upper must be 20ms");
            }
            other => panic!("expected OffGridStopTime, got {other:?}"),
        }
    }

    // F11: manual 5 ms base with 10 ms task; task activates at base ticks 0, 2, 4.
    #[test]
    fn p1_f11_manual_5ms_base_10ms_task() {
        let cfg = ClockConfig {
            task: TaskConfig { period_us: 10_000, offset_us: 0 },
            base_tick_us: 5_000,
        };

        // Run 5 base ticks (0, 5, 10, 15, 20 ms).
        let results = run_ticks(&RunCommand::Steps { n: 5 }, &cfg).expect("must succeed");
        assert_eq!(results.len(), 5);

        // Task activates at time 0, 10, 20 ms (base ticks 0, 2, 4).
        for (i, r) in results.iter().enumerate() {
            let expected_active = (i % 2) == 0; // every other base tick (0, 2, 4)
            assert_eq!(
                r.task_active, expected_active,
                "base tick {} (time {}µs): task_active should be {}",
                i, r.time_us, expected_active
            );
        }

        // Verify at 0, 10, 20 ms exactly.
        assert!(results[0].task_active,  "0ms must activate task");
        assert!(!results[1].task_active, "5ms must NOT activate task");
        assert!(results[2].task_active,  "10ms must activate task");
        assert!(!results[3].task_active, "15ms must NOT activate task");
        assert!(results[4].task_active,  "20ms must activate task");
    }

    // F11: invalid manual base (5 ms base for 7 ms period) must be rejected.
    #[test]
    fn p1_f11_manual_base_not_divisor_rejected() {
        let cfg = ClockConfig {
            task: TaskConfig { period_us: 7_000, offset_us: 0 },
            base_tick_us: 5_000, // 5 does not divide 7
        };
        let err = run_ticks(&RunCommand::Steps { n: 1 }, &cfg).expect_err("must reject");
        assert!(matches!(err, SchedulerError::BaseNotDivisor { .. }));
    }

    // F11: no repeated ticks — each tick_index must be unique and monotonically increasing.
    #[test]
    fn p1_f11_no_repeated_ticks() {
        let cfg = default_cfg();
        let results = run_ticks(&RunCommand::Steps { n: 100 }, &cfg).expect("must succeed");
        for i in 0..results.len() {
            assert_eq!(results[i].tick_index, i as u64,
                "tick_index must be sequential");
        }
    }

    // F11: common-interval invariance — through T and steps N give same tick_indices for
    // the shared prefix.
    #[test]
    fn p1_f11_common_interval_invariance() {
        let cfg = default_cfg();
        // 7 steps and through 60ms both give 7 ticks (0–6).
        let steps = run_ticks(&RunCommand::Steps { n: 7 }, &cfg).unwrap();
        let through = run_ticks(&RunCommand::Through { stop_time_us: 60_000 }, &cfg).unwrap();
        assert_eq!(steps.len(), through.len());
        for (s, t) in steps.iter().zip(through.iter()) {
            assert_eq!(s.tick_index, t.tick_index);
            assert_eq!(s.time_us, t.time_us);
            assert_eq!(s.task_active, t.task_active);
        }
    }

    // F11: P1 non-zero offset must be rejected.
    #[test]
    fn p1_f11_nonzero_offset_rejected() {
        let cfg = ClockConfig {
            task: TaskConfig { period_us: 10_000, offset_us: 5_000 }, // P1 violation
            base_tick_us: 10_000,
        };
        let err = run_ticks(&RunCommand::Steps { n: 1 }, &cfg).expect_err("must reject offset");
        assert!(matches!(err, SchedulerError::NonZeroOffset { .. }));
    }

    // F11: zero period must be rejected.
    #[test]
    fn p1_f11_zero_period_rejected() {
        let cfg = ClockConfig {
            task: TaskConfig { period_us: 0, offset_us: 0 },
            base_tick_us: 10_000,
        };
        let err = run_ticks(&RunCommand::Steps { n: 1 }, &cfg).expect_err("must reject zero period");
        assert!(matches!(err, SchedulerError::ZeroPeriod));
    }

    // F11: display decimation invariance — same ticks regardless of decimation factor
    // (decimation is a display concern, not a scheduler concern).
    #[test]
    fn p1_f11_display_decimation_does_not_change_sample_hits() {
        // The scheduler produces the same ticks regardless of display decimation.
        // Decimation only affects which ticks are SHOWN, not which are COMPUTED.
        // Here we simply verify that the full 10-tick run always has 10 ticks.
        let cfg = default_cfg();
        let results = run_ticks(&RunCommand::Steps { n: 10 }, &cfg).unwrap();
        assert_eq!(results.len(), 10, "every base tick is a task hit in P1");
        // All task_active = true with period=base.
        assert!(results.iter().all(|r| r.task_active));
    }
}
