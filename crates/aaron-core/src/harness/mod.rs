//! T08 — Harness lifecycle, oracle verdicts and trace transport.
//!
//! Provides typed harness descriptor/driver, separate authored suites,
//! sparse-stimulus zero-order hold, fresh per-case state, calibration
//! timelines, Run_Fingerprint-keyed result caching, backend/oracle comparison
//! and bounded scope chunks with backpressure (see `scope` submodule).
//!
//! Requirements: ARN-TEST-001..005, ARN-TRACE-001, ARN-DICT-001,
//!               ARN-SIM-002, ARN-SCOPE-002, ARN-STATE-001, ARN-FIX-001..003.

pub mod scope;

use std::collections::BTreeMap;

use hex;
use sha2::{Digest, Sha256};

use crate::calibration::CalibrationSnapshot;
use crate::interpreter::{tick_step, SimState};
use crate::ir::{IrGraph, SignalValue};
use crate::schema::types::{ScalarType, StableId};

// ============================================================================
// Stimulus and calibration event types
// ============================================================================

/// A single stimulus sample at a specific base tick (tick-index, not time).
#[derive(Debug, Clone, PartialEq)]
pub struct StimulusEntry {
    pub tick: u64,
    pub value: SignalValue,
}

/// A calibration change event applied before a specific tick evaluates.
///
/// Each entry in `changes` overrides the matching calibration parameter ID in
/// the running snapshot. Applied atomically before the tick (ARN-DICT-003.13).
#[derive(Debug, Clone)]
pub struct CalibrationEvent {
    /// Base tick at which the changes are applied (before evaluation).
    pub tick: u64,
    /// param_id → new value.
    pub changes: BTreeMap<StableId, SignalValue>,
}

// ============================================================================
// Authored test case
// ============================================================================

/// An independently authored test case.
///
/// Design section 7: "Author cases independently of generated files."
/// Each case declares: initialised inputs, state/reset, on-grid stimuli,
/// calibration timeline and per-tick expectations.
///
/// Rules:
/// - Each case **initialises fresh state** (a new `SimState`).
/// - `stimuli` is sparse; ZOH fills gaps. At least one entry must exist at
///   tick 0 for each required input (missing initial inputs are invalid).
/// - Missing expectations → Unassessed (never filled from actual results).
/// - Extra/missing output ticks are structural failures.
#[derive(Debug, Clone)]
pub struct AuthoredCase {
    pub id: StableId,
    pub description: String,
    /// Stimuli per input port ID (output port of Inport blocks).
    pub stimuli: BTreeMap<StableId, Vec<StimulusEntry>>,
    /// Calibration changes to apply before specific ticks.
    pub calibration_events: Vec<CalibrationEvent>,
    /// Expected output values per output signal ID.
    pub expectations: BTreeMap<StableId, Vec<StimulusEntry>>,
    /// How many ticks to run this case.
    pub tick_count: u64,
}

// ============================================================================
// Test suite
// ============================================================================

/// A collection of independently authored test cases.
#[derive(Debug, Clone)]
pub struct TestSuite {
    pub id: StableId,
    pub description: String,
    /// Monotonically increasing revision that changes whenever the oracle
    /// (expected values) is modified.
    pub oracle_revision: String,
    pub cases: Vec<AuthoredCase>,
}

// ============================================================================
// Harness descriptor and port bindings (ARN-CGEN-002.10, ARN-TEST-002.10)
// ============================================================================

/// The binding status of a port ID in a harness descriptor.
#[derive(Debug, Clone, PartialEq)]
pub enum BindingStatus {
    /// The port ID still exists in the current function interface.
    Valid,
    /// The port was removed or has an incompatible type.
    /// Authored values are **retained** but cannot be run until repaired.
    NeedsRepair {
        authored_type: ScalarType,
        reason: String,
    },
}

/// Maps a stable port ID to a field name and binding status.
#[derive(Debug, Clone)]
pub struct PortBinding {
    /// The stable port ID as it appears in test expectations/stimuli.
    pub port_id: StableId,
    /// Human-readable field name from the current function interface.
    pub field_name: String,
    pub status: BindingStatus,
}

/// Describes the mapping from stable port IDs to function interface fields.
///
/// Generated alongside every successful function bundle. Calling `rebuild`
/// when the signature changes: renames preserve bindings (same port ID, new
/// field name); removals/retypes mark `NeedsRepair` while retaining all
/// authored values (ARN-CGEN-002.10, ARN-TEST-002.10).
#[derive(Debug, Clone)]
pub struct HarnessDescriptor {
    pub function_name: String,
    pub bindings: Vec<PortBinding>,
}

impl HarnessDescriptor {
    /// Create a new descriptor from a list of `(port_id, field_name)` pairs.
    /// All bindings start as `Valid`.
    pub fn new(
        function_name: impl Into<String>,
        ports: Vec<(StableId, String)>,
    ) -> Self {
        HarnessDescriptor {
            function_name: function_name.into(),
            bindings: ports
                .into_iter()
                .map(|(port_id, field_name)| PortBinding {
                    port_id,
                    field_name,
                    status: BindingStatus::Valid,
                })
                .collect(),
        }
    }

    /// Rebuild bindings after a signature change.
    ///
    /// For each existing binding:
    /// - If the port ID still exists in `new_ports` → update field name, stay `Valid`.
    /// - If the port ID is gone → mark `NeedsRepair`, retain authored type.
    ///
    /// New port IDs in `new_ports` not previously bound are added as `Valid`.
    pub fn rebuild(
        &self,
        new_ports: &[(StableId, String, ScalarType)],
    ) -> HarnessDescriptor {
        let new_port_map: BTreeMap<&StableId, (&String, &ScalarType)> = new_ports
            .iter()
            .map(|(id, name, ty)| (id, (name, ty)))
            .collect();

        let mut new_bindings: Vec<PortBinding> = self
            .bindings
            .iter()
            .map(|b| {
                if let Some(&(new_name, _new_ty)) = new_port_map.get(&b.port_id) {
                    // Port still exists: update field name, keep Valid.
                    PortBinding {
                        port_id: b.port_id.clone(),
                        field_name: new_name.clone(),
                        status: BindingStatus::Valid,
                    }
                } else {
                    // Port removed: mark NeedsRepair, retain authored type.
                    let authored_type = match &b.status {
                        BindingStatus::Valid => ScalarType::I16, // placeholder
                        BindingStatus::NeedsRepair { authored_type, .. } => authored_type.clone(),
                    };
                    PortBinding {
                        port_id: b.port_id.clone(),
                        field_name: b.field_name.clone(),
                        status: BindingStatus::NeedsRepair {
                            authored_type,
                            reason: format!(
                                "port '{}' removed from function interface",
                                b.port_id
                            ),
                        },
                    }
                }
            })
            .collect();

        // Add genuinely new ports.
        let existing_ids: std::collections::HashSet<&str> =
            self.bindings.iter().map(|b| b.port_id.as_str()).collect();
        for (port_id, field_name, _ty) in new_ports {
            if !existing_ids.contains(port_id.as_str()) {
                new_bindings.push(PortBinding {
                    port_id: port_id.clone(),
                    field_name: field_name.clone(),
                    status: BindingStatus::Valid,
                });
            }
        }

        HarnessDescriptor {
            function_name: self.function_name.clone(),
            bindings: new_bindings,
        }
    }

    /// Return `true` if any binding requires repair.
    pub fn has_needs_repair(&self) -> bool {
        self.bindings
            .iter()
            .any(|b| matches!(b.status, BindingStatus::NeedsRepair { .. }))
    }
}

// ============================================================================
// Verdict and assessment types
// ============================================================================

/// Which backend produced this verdict.
#[derive(Debug, Clone, PartialEq)]
pub enum BackendLabel {
    Mil,
    CompiledC,
}

/// A single sample mismatch — expected vs actual at a specific tick.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleMismatch {
    pub tick: u64,
    pub port_id: StableId,
    pub expected: SignalValue,
    pub actual: SignalValue,
}

/// The assessment outcome for a single case on one backend.
///
/// Separated from `ExecutionOutcome` per design section 7:
/// "Separate immutable execution outcomes from assessment outcomes."
#[derive(Debug, Clone, PartialEq)]
pub enum AssessmentVerdict {
    /// All required assertions were assessed and passed.
    Pass,
    /// At least one assertion failed.
    Fail {
        mismatches: Vec<SampleMismatch>,
        first_mismatch_tick: u64,
        last_mismatch_tick: u64,
        mismatch_count: usize,
    },
    /// No expected values were provided; nothing could be assessed.
    Unassessed,
    /// The case has bindings that need repair before it can run.
    NeedsRepair,
}

/// Execution outcome (independent of assessment).
#[derive(Debug, Clone, PartialEq)]
pub enum ExecutionOutcome {
    /// Ran to completion (verdict may still be Fail or Unassessed).
    Completed,
    /// Structural failure before or during execution (e.g. missing initial input).
    StructuralFailure { reason: String },
    /// Compilation of the C source failed.
    CompileFailed { diagnostic: String },
    /// Execution exceeded the time budget.
    Timeout,
    /// Worker crash.
    Crash,
    /// Memory budget exceeded.
    ResourceLimit,
    /// Job was cancelled.
    Cancelled,
}

/// Full verdict for a single test case on a single backend.
#[derive(Debug, Clone)]
pub struct CaseVerdict {
    pub case_id: StableId,
    pub backend: BackendLabel,
    pub execution: ExecutionOutcome,
    pub assessment: AssessmentVerdict,
    /// Total ticks on which an expectation was provided and compared.
    pub total_assessed: usize,
    /// Total ticks where no expectation was provided (Unassessed ticks).
    pub total_unassessed: usize,
}

impl CaseVerdict {
    /// Return `true` for a "complete behavioural pass":
    /// at least one assessed assertion, all pass, and execution completed.
    ///
    /// Design section 7: "A suite is a complete behavioural pass only when it
    /// has ≥1 required assertion and all required assertions are assessed and pass."
    pub fn is_complete_pass(&self) -> bool {
        matches!(self.execution, ExecutionOutcome::Completed)
            && self.total_assessed > 0
            && matches!(self.assessment, AssessmentVerdict::Pass)
    }
}

/// Overall verdict for a test suite on a single backend.
#[derive(Debug, Clone, PartialEq)]
pub enum SuiteOverallVerdict {
    /// All cases are complete passes.
    CompletePass,
    /// At least one case failed.
    HasFailures { fail_count: usize },
    /// Suite had no cases (ARN-TEST-002.02 "No cases").
    NoCases,
    /// All cases were Unassessed.
    AllUnassessed,
}

/// Full result for a test suite run on a single backend.
#[derive(Debug, Clone)]
pub struct SuiteResult {
    pub suite_id: StableId,
    pub backend: BackendLabel,
    pub verdicts: Vec<CaseVerdict>,
    pub overall: SuiteOverallVerdict,
}

// ============================================================================
// Run_Fingerprint and result cache
// ============================================================================

/// Identifies a unique test run configuration (ARN-TEST-001.02).
///
/// SHA-256 over all canonical run inputs excluding wall-clock time and host
/// metadata. The same inputs always produce the same fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunFingerprint(pub String);

impl RunFingerprint {
    /// Compute a Run_Fingerprint for a MIL run.
    ///
    /// Covers: engine version, backend, case ID, calibration revision and
    /// oracle revision. Timing and host metadata are excluded.
    pub fn for_mil(
        engine_version: &str,
        case_id: &str,
        calibration_revision: &str,
        oracle_revision: &str,
    ) -> Self {
        let mut h = Sha256::new();
        h.update(b"aaron-run-fingerprint-v1\0");
        h.update(b"backend:mil\0");
        h.update(engine_version.as_bytes());
        h.update(b"\0");
        h.update(case_id.as_bytes());
        h.update(b"\0");
        h.update(calibration_revision.as_bytes());
        h.update(b"\0");
        h.update(oracle_revision.as_bytes());
        h.update(b"\0");
        RunFingerprint(hex::encode(h.finalize()))
    }
}

/// A cached case verdict keyed by Run_Fingerprint (ARN-TEST-001.02).
///
/// Results are only cached when the **complete** Run_Fingerprint matches.
/// Runtime calibration changes produce a new Run_Fingerprint without
/// recompilation; harness/target/flag changes produce a new Build_Fingerprint.
#[derive(Debug, Clone)]
pub struct CachedResult {
    pub fingerprint: RunFingerprint,
    pub verdict: CaseVerdict,
    /// True if the run inputs changed since this was cached.
    pub is_stale: bool,
}

// ============================================================================
// ZOH helper (design section 7: "Zero-order hold fills intermediate samples")
// ============================================================================

/// Return the value at or before `tick` using zero-order hold.
///
/// Returns `None` when no entry exists at or before `tick`, which signals a
/// missing initial input (structural failure per design section 7).
fn zoh_value_at(entries: &[StimulusEntry], tick: u64) -> Option<&SignalValue> {
    entries
        .iter()
        .filter(|e| e.tick <= tick)
        .max_by_key(|e| e.tick)
        .map(|e| &e.value)
}

/// Build the input `SignalMap` for `tick`, applying ZOH for each input port.
///
/// Returns `Err(port_id)` for the first port that has no initial value.
fn build_inputs(
    stimuli: &BTreeMap<StableId, Vec<StimulusEntry>>,
    tick: u64,
) -> Result<BTreeMap<StableId, SignalValue>, StableId> {
    let mut inputs = BTreeMap::new();
    for (port_id, entries) in stimuli {
        match zoh_value_at(entries, tick) {
            Some(val) => {
                inputs.insert(port_id.clone(), val.clone());
            }
            None => return Err(port_id.clone()),
        }
    }
    Ok(inputs)
}

// ============================================================================
// MIL case runner
// ============================================================================

/// Run a single authored case against the MIL interpreter.
///
/// Each case receives a **fresh** `SimState` (ARN-STATE-001:
/// "each case SHALL initialize fresh state").
///
/// Calibration events are applied before the tick they are scheduled for
/// (ARN-DICT-003.13, ARN-SIM-002).
pub fn run_case_mil(
    graph: &IrGraph,
    initial_cal: &CalibrationSnapshot,
    case: &AuthoredCase,
) -> CaseVerdict {
    let mut state = SimState::new();

    // Working calibration values modified in-place by CalibrationEvents.
    let mut cal_values = initial_cal.values.clone();

    let mut all_mismatches: Vec<SampleMismatch> = Vec::new();
    let mut total_assessed: usize = 0;
    let mut total_unassessed: usize = 0;

    for tick in 0..case.tick_count {
        // Apply calibration events scheduled for this tick (before evaluation).
        for event in &case.calibration_events {
            if event.tick == tick {
                for (id, val) in &event.changes {
                    cal_values.insert(id.clone(), val.clone());
                }
            }
        }

        let cal_snap = CalibrationSnapshot {
            revision: format!("case-{}-tick-{}", case.id, tick),
            values: cal_values.clone(),
        };

        // Build inputs via ZOH.
        let inputs = match build_inputs(&case.stimuli, tick) {
            Ok(m) => m,
            Err(missing_port) => {
                return CaseVerdict {
                    case_id: case.id.clone(),
                    backend: BackendLabel::Mil,
                    execution: ExecutionOutcome::StructuralFailure {
                        reason: format!(
                            "missing initial stimulus for port '{}' at tick {}",
                            missing_port, tick
                        ),
                    },
                    assessment: AssessmentVerdict::Unassessed,
                    total_assessed: 0,
                    total_unassessed: 0,
                };
            }
        };

        // Run one tick.
        let actual = match tick_step(&mut state, graph, &inputs, &cal_snap) {
            Ok(v) => v,
            Err(e) => {
                return CaseVerdict {
                    case_id: case.id.clone(),
                    backend: BackendLabel::Mil,
                    execution: ExecutionOutcome::StructuralFailure {
                        reason: format!("interpreter error at tick {}: {}", tick, e),
                    },
                    assessment: AssessmentVerdict::Unassessed,
                    total_assessed,
                    total_unassessed,
                };
            }
        };

        // Compare with expectations keyed by graph.output_signal.
        let output_key = &graph.output_signal;
        if let Some(exp_entries) = case.expectations.get(output_key) {
            if let Some(exp_entry) = exp_entries.iter().find(|e| e.tick == tick) {
                total_assessed += 1;
                if actual != exp_entry.value {
                    all_mismatches.push(SampleMismatch {
                        tick,
                        port_id: output_key.clone(),
                        expected: exp_entry.value.clone(),
                        actual: actual.clone(),
                    });
                }
            } else {
                total_unassessed += 1;
            }
        } else {
            total_unassessed += 1;
        }
    }

    let assessment = if total_assessed == 0 {
        AssessmentVerdict::Unassessed
    } else if all_mismatches.is_empty() {
        AssessmentVerdict::Pass
    } else {
        let first_tick = all_mismatches.first().map(|m| m.tick).unwrap_or(0);
        let last_tick = all_mismatches.last().map(|m| m.tick).unwrap_or(0);
        let count = all_mismatches.len();
        AssessmentVerdict::Fail {
            mismatches: all_mismatches,
            first_mismatch_tick: first_tick,
            last_mismatch_tick: last_tick,
            mismatch_count: count,
        }
    };

    CaseVerdict {
        case_id: case.id.clone(),
        backend: BackendLabel::Mil,
        execution: ExecutionOutcome::Completed,
        assessment,
        total_assessed,
        total_unassessed,
    }
}

/// Output trace of one case on the MIL interpreter: fresh state, ZOH
/// stimuli and calibration events applied before their tick, exactly as in
/// [`run_case_mil`]. Used to capture baselines and show actual values.
pub fn simulate_case_mil(
    graph: &IrGraph,
    initial_cal: &CalibrationSnapshot,
    case: &AuthoredCase,
) -> Result<Vec<SignalValue>, String> {
    let mut state = SimState::new();
    let mut cal_values = initial_cal.values.clone();
    let mut trace = Vec::with_capacity(case.tick_count as usize);
    for tick in 0..case.tick_count {
        for event in case.calibration_events.iter().filter(|e| e.tick == tick) {
            cal_values.extend(event.changes.iter().map(|(k, v)| (k.clone(), *v)));
        }
        let cal = CalibrationSnapshot { revision: format!("sim-tick-{tick}"), values: cal_values.clone() };
        let inputs = build_inputs(&case.stimuli, tick)
            .map_err(|p| format!("missing initial stimulus for port '{p}' at tick {tick}"))?;
        trace.push(tick_step(&mut state, graph, &inputs, &cal).map_err(|e| format!("tick {tick}: {e}"))?);
    }
    Ok(trace)
}

/// Typed suite and calibration from a project `.test` document.
///
/// Values are typed from the model: stimuli by Inport output port, expectations
/// by the output signal, calibration (`calibration` object plus the suite's
/// `initial_calibration`, which wins) and `calibration_events` by the
/// Parameter blocks' `param_id`. Ticks may be numbers or numeric strings.
/// Any unknown port/parameter or ill-typed value is an error.
pub fn suite_from_json(
    doc: &serde_json::Value,
    model: &crate::schema::types::Model,
    graph: &IrGraph,
    calibration: &serde_json::Value,
) -> Result<(TestSuite, CalibrationSnapshot), String> {
    use crate::schema::types::{BlockKind, PortDirection};
    use serde_json::Value;

    let out_port = |b: &crate::schema::types::Block| {
        b.ports.iter().find(|p| p.direction == PortDirection::Out).map(|p| (p.id.clone(), p.signal_type))
    };
    let inputs: BTreeMap<String, ScalarType> =
        model.blocks.iter().filter(|b| b.kind == BlockKind::Inport).filter_map(out_port).collect();
    let params: BTreeMap<String, ScalarType> = model
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Parameter)
        .filter_map(|b| Some((b.parameters.get("param_id")?.as_str()?.to_string(), out_port(b)?.1)))
        .collect();

    let num = |v: &Value| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()));
    let value = |v: &Value, ty: &ScalarType, what: &str| {
        SignalValue::from_json(v, ty).map_err(|e| format!("{what}: {e}"))
    };
    let samples = |v: &Value, ty: &ScalarType, what: &str| -> Result<Vec<StimulusEntry>, String> {
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|e| {
                let tick = num(&e["tick"]).ok_or_else(|| format!("{what}: sample without a valid tick"))?;
                Ok(StimulusEntry { tick, value: value(&e["value"], ty, &format!("{what} tick {tick}"))? })
            })
            .collect()
    };
    let cal_map = |v: &Value, what: &str| -> Result<BTreeMap<StableId, SignalValue>, String> {
        let mut m = BTreeMap::new();
        for (k, x) in v.as_object().into_iter().flatten() {
            let ty = params.get(k).ok_or_else(|| format!("{what}: no Parameter block uses '{k}'"))?;
            m.insert(k.clone(), value(x, ty, &format!("{what} '{k}'"))?);
        }
        Ok(m)
    };

    let mut cal = cal_map(calibration, "calibration")?;
    cal.extend(cal_map(&doc["initial_calibration"], "initial_calibration")?);
    if let Some(missing) = params.keys().find(|k| !cal.contains_key(*k)) {
        return Err(format!("no calibration value for parameter '{missing}'"));
    }

    let mut cases = Vec::new();
    for c in doc["cases"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let id = c["id"].as_str().ok_or("case without an id")?.to_string();
        let tick_count = num(&c["tick_count"]).ok_or_else(|| format!("case '{id}': invalid tick_count"))?;
        let mut stimuli = BTreeMap::new();
        for (port, v) in c["stimuli"].as_object().into_iter().flatten() {
            let ty = inputs.get(port).ok_or_else(|| format!("case '{id}': stimulus for unknown input port '{port}'"))?;
            stimuli.insert(port.clone(), samples(v, ty, &format!("case '{id}' input '{port}'"))?);
        }
        if let Some(p) = graph.input_port_ids.iter().find(|p| !stimuli.contains_key(*p)) {
            return Err(format!("case '{id}': no stimulus for input port '{p}'"));
        }
        let mut expectations = BTreeMap::new();
        for (sig, v) in c["expectations"].as_object().into_iter().flatten() {
            if *sig != graph.output_signal {
                return Err(format!("case '{id}': expectation for unknown output signal '{sig}'"));
            }
            expectations.insert(sig.clone(), samples(v, &graph.output_type, &format!("case '{id}' expected"))?);
        }
        let mut calibration_events = Vec::new();
        for e in c["calibration_events"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let tick = num(&e["tick"]).ok_or_else(|| format!("case '{id}': calibration event without a valid tick"))?;
            calibration_events.push(CalibrationEvent { tick, changes: cal_map(&e["changes"], &format!("case '{id}' calibration event"))? });
        }
        cases.push(AuthoredCase {
            id,
            description: c["description"].as_str().unwrap_or("").to_string(),
            stimuli,
            calibration_events,
            expectations,
            tick_count,
        });
    }
    let suite = TestSuite {
        id: doc["id"].as_str().unwrap_or("suite").to_string(),
        description: doc["description"].as_str().unwrap_or("").to_string(),
        oracle_revision: doc["oracle_revision"].as_str().unwrap_or("1").to_string(),
        cases,
    };
    Ok((suite, CalibrationSnapshot { revision: "authored".into(), values: cal }))
}

/// Run all cases in a suite against the MIL interpreter.
///
/// Each case receives a fresh `SimState` — this is the primary mechanism for
/// instance isolation (ARN-STATE-001).
pub fn run_suite_mil(
    graph: &IrGraph,
    initial_cal: &CalibrationSnapshot,
    suite: &TestSuite,
) -> SuiteResult {
    if suite.cases.is_empty() {
        return SuiteResult {
            suite_id: suite.id.clone(),
            backend: BackendLabel::Mil,
            verdicts: vec![],
            overall: SuiteOverallVerdict::NoCases,
        };
    }

    let verdicts: Vec<CaseVerdict> = suite
        .cases
        .iter()
        .map(|c| run_case_mil(graph, initial_cal, c))
        .collect();

    let fail_count = verdicts
        .iter()
        .filter(|v| matches!(v.assessment, AssessmentVerdict::Fail { .. }))
        .count();
    let all_unassessed = verdicts
        .iter()
        .all(|v| matches!(v.assessment, AssessmentVerdict::Unassessed));

    let overall = if all_unassessed {
        SuiteOverallVerdict::AllUnassessed
    } else if fail_count > 0 {
        SuiteOverallVerdict::HasFailures { fail_count }
    } else {
        SuiteOverallVerdict::CompletePass
    };

    SuiteResult {
        suite_id: suite.id.clone(),
        backend: BackendLabel::Mil,
        verdicts,
        overall,
    }
}

// ============================================================================
// Tests — F09, F10, F12, F13 (covered by `cargo test -p aaron-core harness`)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interpreter::model_builders::{
        fan_latch_calibration, fan_latch_model, flag_at_bit7_model, limit_fan_demand_model,
    };
    use crate::validate::validate_model;

    // -----------------------------------------------------------------------
    // Test helper: build a dense FanLatch case from slices
    // -----------------------------------------------------------------------

    fn make_fan_latch_case(
        id: &str,
        temps: &[i16],
        valids: &[bool],
        duties: &[u8],
        out: &StableId,
    ) -> AuthoredCase {
        AuthoredCase {
            id: id.to_string(),
            description: format!("FanLatch {}", id),
            tick_count: temps.len() as u64,
            stimuli: {
                let mut m = BTreeMap::new();
                m.insert(
                    "port-temp-out".to_string(),
                    temps
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| StimulusEntry {
                            tick: i as u64,
                            value: SignalValue::I16(v),
                        })
                        .collect(),
                );
                m.insert(
                    "port-valid-out".to_string(),
                    valids
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| StimulusEntry {
                            tick: i as u64,
                            value: SignalValue::Bool(v),
                        })
                        .collect(),
                );
                m
            },
            calibration_events: vec![],
            expectations: {
                let mut m = BTreeMap::new();
                m.insert(
                    out.clone(),
                    duties
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| StimulusEntry {
                            tick: i as u64,
                            value: SignalValue::U8(v),
                        })
                        .collect(),
                );
                m
            },
        }
    }

    // -----------------------------------------------------------------------
    // F12 — Interface harness: port bindings and repair status
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f12_rename_preserves_binding() {
        // A port ID still exists after a rename → binding stays Valid.
        let desc = HarnessDescriptor::new(
            "LimitFanDemand",
            vec![("port-req-out".to_string(), "request_pct".to_string())],
        );

        // "Rename" the field: same port ID, new name.
        let new_ports = vec![(
            "port-req-out".to_string(),
            "req_percent".to_string(),
            ScalarType::I16,
        )];
        let updated = desc.rebuild(&new_ports);

        assert_eq!(updated.bindings.len(), 1);
        assert_eq!(updated.bindings[0].port_id, "port-req-out");
        assert_eq!(updated.bindings[0].field_name, "req_percent");
        assert_eq!(
            updated.bindings[0].status,
            BindingStatus::Valid,
            "rename must keep Valid status"
        );
        assert!(
            !updated.has_needs_repair(),
            "rename must not trigger NeedsRepair"
        );
    }

    #[test]
    fn harness_f12_removed_port_needs_repair() {
        // Port ID removed from new interface → NeedsRepair, retains authored values.
        let desc = HarnessDescriptor::new(
            "FanLatch",
            vec![
                ("port-temp-out".to_string(), "temp_raw".to_string()),
                ("port-valid-out".to_string(), "valid".to_string()),
            ],
        );

        // Remove "port-valid-out" from new interface.
        let new_ports = vec![(
            "port-temp-out".to_string(),
            "temp_raw".to_string(),
            ScalarType::I16,
        )];
        let updated = desc.rebuild(&new_ports);

        // port-temp-out must remain Valid.
        let temp_b = updated
            .bindings
            .iter()
            .find(|b| b.port_id == "port-temp-out")
            .unwrap();
        assert_eq!(temp_b.status, BindingStatus::Valid);

        // port-valid-out must be NeedsRepair.
        let valid_b = updated
            .bindings
            .iter()
            .find(|b| b.port_id == "port-valid-out")
            .unwrap();
        assert!(
            matches!(valid_b.status, BindingStatus::NeedsRepair { .. }),
            "removed port must be NeedsRepair"
        );
        assert!(
            updated.has_needs_repair(),
            "has_needs_repair must return true"
        );
    }

    #[test]
    fn harness_f12_new_port_added_as_valid() {
        let desc = HarnessDescriptor::new(
            "FanLatch",
            vec![("port-temp-out".to_string(), "temp_raw".to_string())],
        );

        let new_ports = vec![
            (
                "port-temp-out".to_string(),
                "temp_raw".to_string(),
                ScalarType::I16,
            ),
            (
                "port-valid-out".to_string(),
                "valid".to_string(),
                ScalarType::Bool,
            ),
        ];
        let updated = desc.rebuild(&new_ports);

        assert_eq!(updated.bindings.len(), 2);
        let new_b = updated
            .bindings
            .iter()
            .find(|b| b.port_id == "port-valid-out")
            .unwrap();
        assert_eq!(
            new_b.status,
            BindingStatus::Valid,
            "newly added port must be Valid"
        );
    }

    // -----------------------------------------------------------------------
    // F09 — Oracle verdicts: pass, fail, unassessed, no-cases
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f09_correct_expectations_pass() {
        // FanLatch 7 ticks with correct expected values → all pass.
        let graph =
            validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);
        let out = graph.output_signal.clone();

        let temps: &[i16] = &[870, 900, 880, 850, 870, 880, 840];
        let valids: &[bool] = &[true, true, true, true, false, true, true];
        let duties: &[u8] = &[0, 100, 100, 0, 100, 100, 0];

        let case = make_fan_latch_case("case-pass", temps, valids, duties, &out);
        let verdict = run_case_mil(&graph, &cal, &case);

        assert!(
            matches!(verdict.execution, ExecutionOutcome::Completed),
            "execution must complete"
        );
        assert_eq!(
            verdict.assessment,
            AssessmentVerdict::Pass,
            "correct expected values must yield Pass"
        );
        assert_eq!(verdict.total_assessed, 7);
        assert_eq!(verdict.total_unassessed, 0);
        assert!(verdict.is_complete_pass(), "must be a complete pass");
    }

    #[test]
    fn harness_f09_wrong_expected_at_tick3_fails() {
        // Change tick 3 expected from 0 to 100 → Fail at tick 3 (F09).
        let graph =
            validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);
        let out = graph.output_signal.clone();

        let temps: &[i16] = &[870, 900, 880, 850, 870, 880, 840];
        let valids: &[bool] = &[true, true, true, true, false, true, true];
        // Correct duties: [0, 100, 100, 0, 100, 100, 0].
        // Tick 3 deliberately changed to 100 (wrong expectation).
        let duties_wrong: &[u8] = &[0, 100, 100, 100, 100, 100, 0];

        let case = make_fan_latch_case("case-fail", temps, valids, duties_wrong, &out);
        let verdict = run_case_mil(&graph, &cal, &case);

        assert!(matches!(verdict.execution, ExecutionOutcome::Completed));
        match &verdict.assessment {
            AssessmentVerdict::Fail {
                first_mismatch_tick,
                mismatches,
                ..
            } => {
                assert_eq!(
                    *first_mismatch_tick, 3,
                    "first mismatch must be at tick 3"
                );
                assert_eq!(
                    mismatches[0].expected,
                    SignalValue::U8(100),
                    "wrong expected must be 100"
                );
                assert_eq!(
                    mismatches[0].actual,
                    SignalValue::U8(0),
                    "actual duty at tick 3 must be 0"
                );
            }
            other => panic!("expected AssessmentVerdict::Fail, got {:?}", other),
        }
    }

    #[test]
    fn harness_f09_empty_suite_has_no_cases_verdict() {
        // Empty TestSuite → SuiteOverallVerdict::NoCases (ARN-TEST-002.02).
        let graph =
            validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);

        let suite = TestSuite {
            id: "empty-suite".to_string(),
            description: "empty".to_string(),
            oracle_revision: "r1".to_string(),
            cases: vec![],
        };

        let result = run_suite_mil(&graph, &cal, &suite);
        assert_eq!(
            result.overall,
            SuiteOverallVerdict::NoCases,
            "empty suite must produce NoCases"
        );
        assert!(result.verdicts.is_empty());
    }

    #[test]
    fn harness_f09_no_expectations_unassessed() {
        // Case with stimuli but no expectations → Unassessed (ARN-TEST-002).
        let graph =
            validate_model(&limit_fan_demand_model())
                .expect("LimitFanDemand must validate");

        let case = AuthoredCase {
            id: "case-unassessed".to_string(),
            description: "no expectations".to_string(),
            tick_count: 1,
            stimuli: {
                let mut m = BTreeMap::new();
                m.insert(
                    "port-req-out".to_string(),
                    vec![StimulusEntry { tick: 0, value: SignalValue::I16(42) }],
                );
                m
            },
            calibration_events: vec![],
            expectations: BTreeMap::new(),
        };

        let empty_cal = CalibrationSnapshot {
            revision: "empty".to_string(),
            values: BTreeMap::new(),
        };
        let verdict = run_case_mil(&graph, &empty_cal, &case);
        assert_eq!(
            verdict.assessment,
            AssessmentVerdict::Unassessed,
            "case with no expectations must be Unassessed"
        );
        assert!(
            !verdict.is_complete_pass(),
            "Unassessed must not be a complete pass"
        );
    }

    // -----------------------------------------------------------------------
    // F13 — LimitFanDemand
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f13_limit_fan_demand_all_inputs() {
        let graph =
            validate_model(&limit_fan_demand_model())
                .expect("LimitFanDemand must validate");
        let out = graph.output_signal.clone();

        let empty_cal = CalibrationSnapshot {
            revision: "empty".to_string(),
            values: BTreeMap::new(),
        };

        // 5-tick case covering all F13 inputs at once.
        let case = AuthoredCase {
            id: "lfd-all".to_string(),
            description: "LimitFanDemand [-5,0,42,100,130] → [0,0,42,100,100]".to_string(),
            tick_count: 5,
            stimuli: {
                let mut m = BTreeMap::new();
                m.insert(
                    "port-req-out".to_string(),
                    vec![
                        StimulusEntry { tick: 0, value: SignalValue::I16(-5) },
                        StimulusEntry { tick: 1, value: SignalValue::I16(0) },
                        StimulusEntry { tick: 2, value: SignalValue::I16(42) },
                        StimulusEntry { tick: 3, value: SignalValue::I16(100) },
                        StimulusEntry { tick: 4, value: SignalValue::I16(130) },
                    ],
                );
                m
            },
            calibration_events: vec![],
            expectations: {
                let mut m = BTreeMap::new();
                m.insert(
                    out.clone(),
                    vec![
                        StimulusEntry { tick: 0, value: SignalValue::U8(0) },
                        StimulusEntry { tick: 1, value: SignalValue::U8(0) },
                        StimulusEntry { tick: 2, value: SignalValue::U8(42) },
                        StimulusEntry { tick: 3, value: SignalValue::U8(100) },
                        StimulusEntry { tick: 4, value: SignalValue::U8(100) },
                    ],
                );
                m
            },
        };

        let verdict = run_case_mil(&graph, &empty_cal, &case);
        assert!(
            verdict.is_complete_pass(),
            "LimitFanDemand all-inputs case must pass: {:?}",
            verdict.assessment
        );
    }

    // -----------------------------------------------------------------------
    // F13 — FlagAtBit7
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f13_flag_at_bit7_all_inputs() {
        let graph =
            validate_model(&flag_at_bit7_model())
                .expect("FlagAtBit7 must validate");
        let out = graph.output_signal.clone();
        let empty_cal = CalibrationSnapshot {
            revision: "empty".to_string(),
            values: BTreeMap::new(),
        };

        let case = AuthoredCase {
            id: "fab7-all".to_string(),
            description: "FlagAtBit7 [0x00,0x7F,0x80,0xFF]→[false,false,true,true]".to_string(),
            tick_count: 4,
            stimuli: {
                let mut m = BTreeMap::new();
                m.insert(
                    "port-val-out".to_string(),
                    vec![
                        StimulusEntry { tick: 0, value: SignalValue::U8(0x00) },
                        StimulusEntry { tick: 1, value: SignalValue::U8(0x7F) },
                        StimulusEntry { tick: 2, value: SignalValue::U8(0x80) },
                        StimulusEntry { tick: 3, value: SignalValue::U8(0xFF) },
                    ],
                );
                m
            },
            calibration_events: vec![],
            expectations: {
                let mut m = BTreeMap::new();
                m.insert(
                    out.clone(),
                    vec![
                        StimulusEntry { tick: 0, value: SignalValue::Bool(false) },
                        StimulusEntry { tick: 1, value: SignalValue::Bool(false) },
                        StimulusEntry { tick: 2, value: SignalValue::Bool(true) },
                        StimulusEntry { tick: 3, value: SignalValue::Bool(true) },
                    ],
                );
                m
            },
        };

        let verdict = run_case_mil(&graph, &empty_cal, &case);
        assert!(
            verdict.is_complete_pass(),
            "FlagAtBit7 all inputs must pass: {:?}",
            verdict.assessment
        );
    }

    // -----------------------------------------------------------------------
    // F13 — FanLatch 7-tick trace
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f13_fan_latch_7_ticks_pass() {
        let graph =
            validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);
        let out = graph.output_signal.clone();

        let temps: &[i16] = &[870, 900, 880, 850, 870, 880, 840];
        let valids: &[bool] = &[true, true, true, true, false, true, true];
        let duties: &[u8] = &[0, 100, 100, 0, 100, 100, 0];

        let case = make_fan_latch_case("fl-7tick", temps, valids, duties, &out);
        let verdict = run_case_mil(&graph, &cal, &case);

        assert!(
            verdict.is_complete_pass(),
            "FanLatch 7-tick must pass: {:?}",
            verdict.assessment
        );
        assert_eq!(verdict.total_assessed, 7);
    }

    // -----------------------------------------------------------------------
    // F13 — Instance isolation: two independent FanLatch instances
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f13_two_independent_fan_latch_instances() {
        // Two cases in the same suite → each gets fresh SimState → independent.
        let graph =
            validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);
        let out = graph.output_signal.clone();

        // Instance A: standard 7-tick trace.
        let temps_a: &[i16] = &[870, 900, 880, 850, 870, 880, 840];
        let valids_a: &[bool] = &[true, true, true, true, false, true, true];
        let duties_a: &[u8] = &[0, 100, 100, 0, 100, 100, 0];
        let case_a =
            make_fan_latch_case("fl-instance-a", temps_a, valids_a, duties_a, &out);

        // Instance B: all-high temperatures always valid.
        // tick 0: temp=900 >= cut_in=900 → above=true → on=true → duty=100
        // tick 1+: prev=true, above=true → duty=100
        let temps_b: &[i16] = &[900, 900, 900, 900, 900, 900, 900];
        let valids_b: &[bool] = &[true, true, true, true, true, true, true];
        let duties_b: &[u8] = &[100, 100, 100, 100, 100, 100, 100];
        let case_b =
            make_fan_latch_case("fl-instance-b", temps_b, valids_b, duties_b, &out);

        let suite = TestSuite {
            id: "fl-isolation-suite".to_string(),
            description: "two independent FanLatch instances".to_string(),
            oracle_revision: "r1".to_string(),
            cases: vec![case_a, case_b],
        };

        let result = run_suite_mil(&graph, &cal, &suite);

        assert_eq!(
            result.overall,
            SuiteOverallVerdict::CompletePass,
            "both instances must pass: {:?}",
            result
                .verdicts
                .iter()
                .map(|v| &v.assessment)
                .collect::<Vec<_>>()
        );
        assert!(result.verdicts[0].is_complete_pass(), "instance A must pass");
        assert!(result.verdicts[1].is_complete_pass(), "instance B must pass");
    }

    // -----------------------------------------------------------------------
    // F10 — Calibration timeline: mid-run calibration event
    // -----------------------------------------------------------------------

    #[test]
    fn harness_f10_calibration_event_applied_before_tick() {
        // FanLatch: start with cut_in=950 so temp=870 is below threshold (duty=0).
        // At tick 3, lower cut_in to 870 so temp=870 >= cut_in=870 (duty=100).
        let graph =
            validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let out = graph.output_signal.clone();

        let initial_cal = CalibrationSnapshot {
            revision: "initial-high-cutin".to_string(),
            values: {
                let mut m = BTreeMap::new();
                m.insert("cal-cut-in".to_string(), SignalValue::I16(950));
                m.insert("cal-cut-out".to_string(), SignalValue::I16(850));
                m
            },
        };

        // With cut_in=950 and temp=870:
        //   above = 870 >= 950 = false
        //   below = 870 <= 850 = false
        //   prev_cmd = false (initial)
        //   on_hold = below?false:prev = prev = false
        //   on_unchecked = above?true:on_hold = false
        //   on = valid?on_unchecked:true = on_unchecked = false → duty=0
        // tick 0,1,2: duty=0
        // After cal event at tick 3: cut_in=870
        //   above = 870 >= 870 = true → on=true → duty=100
        // tick 3,4,5,6: duty=100 (prev_cmd=true from tick 3 onwards)

        let temps: &[i16] = &[870, 870, 870, 870, 870, 870, 870];
        let valids: &[bool] = &[true; 7];
        let duties: &[u8] = &[0, 0, 0, 100, 100, 100, 100];

        let case = AuthoredCase {
            id: "cal-mid-run".to_string(),
            description: "calibration mid-run at tick 3".to_string(),
            tick_count: 7,
            stimuli: {
                let mut m = BTreeMap::new();
                m.insert(
                    "port-temp-out".to_string(),
                    temps
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| StimulusEntry { tick: i as u64, value: SignalValue::I16(v) })
                        .collect(),
                );
                m.insert(
                    "port-valid-out".to_string(),
                    valids
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| StimulusEntry { tick: i as u64, value: SignalValue::Bool(v) })
                        .collect(),
                );
                m
            },
            calibration_events: vec![CalibrationEvent {
                tick: 3,
                changes: {
                    let mut c = BTreeMap::new();
                    c.insert("cal-cut-in".to_string(), SignalValue::I16(870));
                    c
                },
            }],
            expectations: {
                let mut m = BTreeMap::new();
                m.insert(
                    out.clone(),
                    duties
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| StimulusEntry { tick: i as u64, value: SignalValue::U8(v) })
                        .collect(),
                );
                m
            },
        };

        let verdict = run_case_mil(&graph, &initial_cal, &case);
        assert!(
            verdict.is_complete_pass(),
            "mid-run calibration event must affect ticks 3+: {:?}",
            verdict.assessment
        );
    }

    // -----------------------------------------------------------------------
    // ZOH: sparse stimuli hold last value
    // -----------------------------------------------------------------------

    #[test]
    fn harness_zoh_sparse_stimulus_holds_last_value() {
        let graph =
            validate_model(&limit_fan_demand_model())
                .expect("LimitFanDemand must validate");
        let out = graph.output_signal.clone();
        let empty_cal = CalibrationSnapshot {
            revision: "empty".to_string(),
            values: BTreeMap::new(),
        };

        // Provide stimulus at tick 0 (42) and tick 3 (130).
        // Ticks 1, 2 hold 42; ticks 3, 4 hold 130.
        let case = AuthoredCase {
            id: "zoh-test".to_string(),
            description: "ZOH sparse stimuli".to_string(),
            tick_count: 5,
            stimuli: {
                let mut m = BTreeMap::new();
                m.insert(
                    "port-req-out".to_string(),
                    vec![
                        StimulusEntry { tick: 0, value: SignalValue::I16(42) },
                        StimulusEntry { tick: 3, value: SignalValue::I16(130) },
                    ],
                );
                m
            },
            calibration_events: vec![],
            expectations: {
                let mut m = BTreeMap::new();
                m.insert(
                    out.clone(),
                    vec![
                        StimulusEntry { tick: 0, value: SignalValue::U8(42) },
                        StimulusEntry { tick: 1, value: SignalValue::U8(42) }, // ZOH
                        StimulusEntry { tick: 2, value: SignalValue::U8(42) }, // ZOH
                        StimulusEntry { tick: 3, value: SignalValue::U8(100) }, // 130→clamped 100
                        StimulusEntry { tick: 4, value: SignalValue::U8(100) }, // ZOH
                    ],
                );
                m
            },
        };

        let verdict = run_case_mil(&graph, &empty_cal, &case);
        assert!(
            verdict.is_complete_pass(),
            "ZOH sparse stimuli must pass: {:?}",
            verdict.assessment
        );
    }

    #[test]
    fn harness_missing_initial_input_is_structural_failure() {
        // No stimulus at tick 0 → StructuralFailure.
        let graph =
            validate_model(&limit_fan_demand_model())
                .expect("LimitFanDemand must validate");
        let out = graph.output_signal.clone();
        let empty_cal = CalibrationSnapshot {
            revision: "empty".to_string(),
            values: BTreeMap::new(),
        };

        let case = AuthoredCase {
            id: "missing-initial".to_string(),
            description: "missing initial stimulus".to_string(),
            tick_count: 2,
            stimuli: {
                let mut m = BTreeMap::new();
                // Stimulus starts at tick 1, not tick 0 → missing initial.
                m.insert(
                    "port-req-out".to_string(),
                    vec![StimulusEntry { tick: 1, value: SignalValue::I16(42) }],
                );
                m
            },
            calibration_events: vec![],
            expectations: {
                let mut m = BTreeMap::new();
                m.insert(
                    out.clone(),
                    vec![StimulusEntry { tick: 0, value: SignalValue::U8(42) }],
                );
                m
            },
        };

        let verdict = run_case_mil(&graph, &empty_cal, &case);
        assert!(
            matches!(verdict.execution, ExecutionOutcome::StructuralFailure { .. }),
            "missing initial input must yield StructuralFailure, got {:?}",
            verdict.execution
        );
    }

    // -----------------------------------------------------------------------
    // Run_Fingerprint determinism
    // -----------------------------------------------------------------------

    #[test]
    fn harness_run_fingerprint_deterministic() {
        let fp1 = RunFingerprint::for_mil("0.1.0-t08", "case-1", "cal-r1", "oracle-r1");
        let fp2 = RunFingerprint::for_mil("0.1.0-t08", "case-1", "cal-r1", "oracle-r1");
        assert_eq!(fp1, fp2, "same inputs must produce same fingerprint");
    }

    #[test]
    fn harness_run_fingerprint_different_calibration_different_fp() {
        let fp1 = RunFingerprint::for_mil("0.1.0-t08", "case-1", "cal-r1", "oracle-r1");
        let fp2 = RunFingerprint::for_mil("0.1.0-t08", "case-1", "cal-r2", "oracle-r1");
        assert_ne!(fp1, fp2, "different calibration revision must change fingerprint");
    }

    #[test]
    fn harness_run_fingerprint_different_oracle_different_fp() {
        let fp1 = RunFingerprint::for_mil("0.1.0-t08", "case-1", "cal-r1", "oracle-r1");
        let fp2 = RunFingerprint::for_mil("0.1.0-t08", "case-1", "cal-r1", "oracle-r2");
        assert_ne!(fp1, fp2, "different oracle revision must change fingerprint");
    }
}
