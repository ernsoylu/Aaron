//! Reference interpreter (MIL simulation) — T05.
//!
//! Evaluates a validated `IrGraph` one tick at a time.
//!
//! Tick protocol (design section 5):
//!   1. Snapshot inputs and calibration.
//!   2. Seed Unit Delay outputs from saved states (or initial values at tick 0).
//!   3. Evaluate combinational blocks in topological order.
//!   4. Stage Unit Delay new values (after all blocks are evaluated).
//!   5. Commit staged state → new state map.
//!   6. Publish outputs.
//!
//! Multiple `SimState` objects are fully independent (Property 3 / ARN-STATE-001).

use std::collections::BTreeMap;

use crate::calibration::CalibrationSnapshot;
use crate::ir::{IrGraph, IrNode, IrNodeKind, SignalMap, SignalValue};
use crate::schema::types::StableId;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors the interpreter can produce at runtime.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum InterpError {
    #[error("missing input signal for port {port_id}")]
    MissingInput { port_id: String },

    #[error("missing calibration value for parameter {param_id}")]
    MissingCalibration { param_id: String },

    #[error("missing signal {port_id} at evaluation step")]
    MissingSignal { port_id: String },
}

// ---------------------------------------------------------------------------
// Simulation state
// ---------------------------------------------------------------------------

/// Per-instance interpreter state.
///
/// Calling `tick_step` advances the state by exactly one base tick.
/// Multiple instances of `SimState` using the same `IrGraph` are independent.
#[derive(Debug, Clone)]
pub struct SimState {
    /// Current base tick index (0-based).
    pub tick: u64,
    /// Unit Delay state values, keyed by block ID.
    pub delay_states: BTreeMap<StableId, SignalValue>,
    /// Library block state slots, keyed by block ID.
    pub lib_states: BTreeMap<StableId, Vec<SignalValue>>,
}

impl SimState {
    /// Create a new, uninitialized simulation state.
    pub fn new() -> Self {
        SimState { tick: 0, delay_states: BTreeMap::new(), lib_states: BTreeMap::new() }
    }

    /// Reset to initial state: tick 0, all Unit Delay states cleared.
    pub fn reset(&mut self) {
        self.tick = 0;
        self.delay_states.clear();
        self.lib_states.clear();
    }
}

impl Default for SimState {
    fn default() -> Self { Self::new() }
}

// ---------------------------------------------------------------------------
// Tick execution
// ---------------------------------------------------------------------------

/// Execute one base tick on the given graph with the provided inputs.
///
/// `inputs` maps Inport output-port IDs → signal values.
/// `calibration` supplies Parameter block values (snapshotted at tick start).
///
/// Returns the function's output value for this tick.
pub fn tick_step(
    state: &mut SimState,
    graph: &IrGraph,
    inputs: &SignalMap,
    calibration: &CalibrationSnapshot,
) -> Result<SignalValue, InterpError> {
    let mut sig: SignalMap = BTreeMap::new();

    // Phase 1: Seed Unit Delay outputs from previous state (or initial value).
    for node in &graph.nodes {
        if let IrNodeKind::UnitDelay { state_id, initial_value, .. } = &node.kind {
            let val = state
                .delay_states
                .get(state_id)
                .cloned()
                .unwrap_or_else(|| initial_value.clone());
            sig.insert(node.output_port_id.clone(), val);
        }
    }

    // Phase 2: Evaluate all nodes in topological order.
    for node in &graph.nodes {
        if matches!(node.kind, IrNodeKind::UnitDelay { .. }) {
            // Already seeded; skip re-evaluation.
            continue;
        }
        if let IrNodeKind::Lib { op, inputs } = &node.kind {
            let s = state.lib_states.entry(node.source_block_id.clone()).or_insert_with(|| op.init_state());
            // Non-feedthrough outputs depend on state only; their inputs may
            // not be evaluated yet (they close a feedback loop).
            let u = if op.feedthrough() { read_all(&sig, inputs)? } else { Vec::new() };
            sig.insert(node.output_port_id.clone(), op.eval(node.output_type, &u, s));
            continue;
        }
        let val = eval_node(node, &sig, inputs, calibration)?;
        sig.insert(node.output_port_id.clone(), val);
    }

    // Phase 3: Stage Unit Delay new values (read from fully-evaluated signal map).
    let mut staged: BTreeMap<StableId, SignalValue> = BTreeMap::new();
    for node in &graph.nodes {
        if let IrNodeKind::UnitDelay { state_id, input_signal, .. } = &node.kind {
            let next_val = sig.get(input_signal).cloned().ok_or_else(|| {
                InterpError::MissingSignal { port_id: input_signal.clone() }
            })?;
            staged.insert(state_id.clone(), next_val);
        }
    }

    let mut staged_lib: Vec<(StableId, Vec<SignalValue>)> = Vec::new();
    for node in &graph.nodes {
        if let IrNodeKind::Lib { op, inputs } = &node.kind {
            let s = &state.lib_states[&node.source_block_id];
            if !s.is_empty() {
                let u = read_all(&sig, inputs)?;
                staged_lib.push((node.source_block_id.clone(), op.next_state(&u, s, sig[&node.output_port_id])));
            }
        }
    }

    // Phase 4: Commit staged states.
    for (k, v) in staged {
        state.delay_states.insert(k, v);
    }
    state.lib_states.extend(staged_lib);

    state.tick += 1;

    // Phase 5: Return output signal.
    sig.get(&graph.output_signal)
        .cloned()
        .ok_or_else(|| InterpError::MissingSignal { port_id: graph.output_signal.clone() })
}

fn read_all(sig: &SignalMap, ids: &[StableId]) -> Result<Vec<SignalValue>, InterpError> {
    ids.iter()
        .map(|id| sig.get(id).copied().ok_or_else(|| InterpError::MissingSignal { port_id: id.clone() }))
        .collect()
}

fn eval_node(
    node: &IrNode,
    sig: &SignalMap,
    inputs: &SignalMap,
    calibration: &CalibrationSnapshot,
) -> Result<SignalValue, InterpError> {
    let read = |port_id: &StableId| -> Result<SignalValue, InterpError> {
        sig.get(port_id)
            .cloned()
            .ok_or_else(|| InterpError::MissingSignal { port_id: port_id.clone() })
    };

    match &node.kind {
        IrNodeKind::Inport => {
            inputs.get(&node.output_port_id).cloned().ok_or_else(|| {
                InterpError::MissingInput { port_id: node.output_port_id.clone() }
            })
        }
        IrNodeKind::Constant { value } => Ok(value.clone()),
        IrNodeKind::Parameter { param_id } => {
            calibration.values.get(param_id).cloned().ok_or_else(|| {
                InterpError::MissingCalibration { param_id: param_id.clone() }
            })
        }
        IrNodeKind::Add { lhs, rhs } => Ok(SignalValue::add_saturate(&read(lhs)?, &read(rhs)?)),
        IrNodeKind::Subtract { lhs, rhs } => Ok(SignalValue::sub_saturate(&read(lhs)?, &read(rhs)?)),
        IrNodeKind::Saturation { input, lower, upper } => {
            Ok(SignalValue::saturate(&read(input)?, lower, upper))
        }
        IrNodeKind::Cast { input } => Ok(read(input)?.cast_to(&node.output_type)),
        IrNodeKind::BoolAnd { lhs, rhs } => {
            Ok(SignalValue::Bool(read(lhs)?.as_bool() && read(rhs)?.as_bool()))
        }
        IrNodeKind::BoolOr { lhs, rhs } => {
            Ok(SignalValue::Bool(read(lhs)?.as_bool() || read(rhs)?.as_bool()))
        }
        IrNodeKind::BoolNot { input } => Ok(SignalValue::Bool(!read(input)?.as_bool())),
        IrNodeKind::Compare { lhs, rhs, op } => {
            Ok(SignalValue::Bool(op.apply(&read(lhs)?, &read(rhs)?)))
        }
        IrNodeKind::Switch { control, true_branch, false_branch } => {
            if read(control)?.as_bool() { read(true_branch) } else { read(false_branch) }
        }
        IrNodeKind::BitwiseAnd { lhs, rhs } => {
            Ok(SignalValue::bitwise_and(&read(lhs)?, &read(rhs)?))
        }
        IrNodeKind::Probe { input } => read(input),
        IrNodeKind::Lib { .. } => unreachable!("library nodes are evaluated in tick_step"),
        IrNodeKind::UnitDelay { .. } => {
            // Pre-seeded in Phase 1; reached only if something went wrong.
            sig.get(&node.output_port_id)
                .cloned()
                .ok_or_else(|| InterpError::MissingSignal { port_id: node.output_port_id.clone() })
        }
    }
}

// ---------------------------------------------------------------------------
// Model builders (pub for reuse in CLI/integration tests and codegen)
// ---------------------------------------------------------------------------

pub mod model_builders {
    //! Programmatic model builders for F13 worked-function tests.

    use crate::calibration::CalibrationSnapshot;
    use crate::ir::SignalValue;
    use crate::schema::types::{
        Block, BlockKind, Connection, Model, PortDescriptor, PortDirection, ScalarType,
    };

    fn port(id: &str, name: &str, dir: PortDirection, ty: ScalarType, dft: bool) -> PortDescriptor {
        PortDescriptor {
            id: id.to_string(), name: name.to_string(),
            direction: dir, signal_type: ty, direct_feedthrough: dft,
        }
    }
    pub(crate) fn out(id: &str, name: &str, ty: ScalarType) -> PortDescriptor {
        port(id, name, PortDirection::Out, ty, false)
    }
    pub(crate) fn inp(id: &str, name: &str, ty: ScalarType) -> PortDescriptor {
        port(id, name, PortDirection::In, ty, true)
    }
    pub(crate) fn conn(id: &str, from: &str, to: &str) -> Connection {
        Connection { id: id.to_string(), from_port: from.to_string(), to_port: to.to_string() }
    }

    // -----------------------------------------------------------------------
    // LimitFanDemand: request_pct (i16) → Sat[0,100](i16) → Cast(u8) → result
    // -----------------------------------------------------------------------
    pub fn limit_fan_demand_model() -> Model {
        Model {
            id: "m-lfd".to_string(),
            name: "LimitFanDemand".to_string(),
            blocks: vec![
                Block {
                    id: "blk-inport-req".to_string(), kind: BlockKind::Inport,
                    name: "request_pct".to_string(),
                    ports: vec![out("port-req-out", "out", ScalarType::I16)],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-sat".to_string(), kind: BlockKind::Saturation,
                    name: "clamp".to_string(),
                    ports: vec![inp("port-sat-in", "in", ScalarType::I16),
                                out("port-sat-out", "out", ScalarType::I16)],
                    parameters: serde_json::json!({ "lower": 0, "upper": 100 }),
                },
                Block {
                    id: "blk-cast".to_string(), kind: BlockKind::Cast,
                    name: "to_u8".to_string(),
                    ports: vec![inp("port-cast-in", "in", ScalarType::I16),
                                out("port-cast-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-outport".to_string(), kind: BlockKind::Outport,
                    name: "result".to_string(),
                    ports: vec![inp("port-result-in", "in", ScalarType::U8)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                conn("c1", "port-req-out", "port-sat-in"),
                conn("c2", "port-sat-out", "port-cast-in"),
                conn("c3", "port-cast-out", "port-result-in"),
            ],
        }
    }

    // -----------------------------------------------------------------------
    // FlagAtBit7: value (u8) → BitwiseAnd(0x80) → Compare(!=0) → result (bool)
    // -----------------------------------------------------------------------
    pub fn flag_at_bit7_model() -> Model {
        Model {
            id: "m-fab7".to_string(),
            name: "FlagAtBit7".to_string(),
            blocks: vec![
                Block {
                    id: "blk-inport-val".to_string(), kind: BlockKind::Inport,
                    name: "value".to_string(),
                    ports: vec![out("port-val-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-mask".to_string(), kind: BlockKind::Constant,
                    name: "mask_0x80".to_string(),
                    ports: vec![out("port-mask-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({ "value": 128 }), // 0x80
                },
                Block {
                    id: "blk-band".to_string(), kind: BlockKind::BitwiseAnd,
                    name: "and_mask".to_string(),
                    ports: vec![inp("port-band-in0", "lhs", ScalarType::U8),
                                inp("port-band-in1", "rhs", ScalarType::U8),
                                out("port-band-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-zero".to_string(), kind: BlockKind::Constant,
                    name: "zero".to_string(),
                    ports: vec![out("port-zero-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({ "value": 0 }),
                },
                Block {
                    id: "blk-cmp".to_string(), kind: BlockKind::Compare,
                    name: "nonzero".to_string(),
                    ports: vec![
                        inp("port-cmp-in0", "lhs", ScalarType::U8),
                        inp("port-cmp-in1", "rhs", ScalarType::U8),
                        PortDescriptor {
                            id: "port-cmp-out".to_string(), name: "out".to_string(),
                            direction: PortDirection::Out, signal_type: ScalarType::Bool,
                            direct_feedthrough: false,
                        },
                    ],
                    parameters: serde_json::json!({ "op": "!=" }),
                },
                Block {
                    id: "blk-outport".to_string(), kind: BlockKind::Outport,
                    name: "result".to_string(),
                    ports: vec![PortDescriptor {
                        id: "port-result-in".to_string(), name: "in".to_string(),
                        direction: PortDirection::In, signal_type: ScalarType::Bool,
                        direct_feedthrough: true,
                    }],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                conn("c1", "port-val-out", "port-band-in0"),
                conn("c2", "port-mask-out", "port-band-in1"),
                conn("c3", "port-band-out", "port-cmp-in0"),
                conn("c4", "port-zero-out", "port-cmp-in1"),
                conn("c5", "port-cmp-out", "port-result-in"),
            ],
        }
    }

    // -----------------------------------------------------------------------
    // FanLatch: stateful hysteresis controller (design section 6).
    //
    // Inputs:     temp_raw (i16), valid (bool)
    // Parameters: cut_in (i16), cut_out (i16)   ← calibration keys: "cal-cut-in", "cal-cut-out"
    // State:      previous_command (bool, initial=false)   ← UnitDelay
    //
    // Logic:
    //   above = temp_raw >= cut_in
    //   below = temp_raw <= cut_out
    //   not_valid = !valid
    //   on_hold = below ? false : previous_command
    //   on_unchecked = above ? true : on_hold
    //   on = not_valid ? true : on_unchecked
    //   duty = on ? 100(u8) : 0(u8)
    // -----------------------------------------------------------------------
    pub fn fan_latch_model() -> Model {
        // Bool port shorthands.
        let bout = |id: &str, name: &str| out(id, name, ScalarType::Bool);
        let binp = |id: &str, name: &str| inp(id, name, ScalarType::Bool);
        // UnitDelay INPUT has direct_feedthrough = false (breaks cycles).
        let delay_inp = |id: &str, name: &str| PortDescriptor {
            id: id.to_string(), name: name.to_string(),
            direction: PortDirection::In, signal_type: ScalarType::Bool,
            direct_feedthrough: false,  // ← key: no same-tick dependency
        };

        Model {
            id: "m-fanlatch".to_string(),
            name: "FanLatch".to_string(),
            blocks: vec![
                // Inports
                Block { id: "blk-temp".to_string(), kind: BlockKind::Inport,
                    name: "temp_raw".to_string(),
                    ports: vec![out("port-temp-out", "out", ScalarType::I16)],
                    parameters: serde_json::json!({}) },
                Block { id: "blk-valid".to_string(), kind: BlockKind::Inport,
                    name: "valid".to_string(),
                    ports: vec![bout("port-valid-out", "out")],
                    parameters: serde_json::json!({}) },
                // Parameters (calibration)
                Block { id: "blk-cutin".to_string(), kind: BlockKind::Parameter,
                    name: "cut_in".to_string(),
                    ports: vec![out("port-cutin-out", "out", ScalarType::I16)],
                    parameters: serde_json::json!({ "param_id": "cal-cut-in" }) },
                Block { id: "blk-cutout".to_string(), kind: BlockKind::Parameter,
                    name: "cut_out".to_string(),
                    ports: vec![out("port-cutout-out", "out", ScalarType::I16)],
                    parameters: serde_json::json!({ "param_id": "cal-cut-out" }) },
                // Unit Delay (previous_command) — dft=false on input breaks cycle
                Block { id: "blk-delay".to_string(), kind: BlockKind::UnitDelay,
                    name: "prev_cmd".to_string(),
                    ports: vec![delay_inp("port-delay-in", "in"),
                                bout("port-delay-out", "out")],
                    parameters: serde_json::json!({ "initial_value": false }) },
                // above = temp_raw >= cut_in
                Block { id: "blk-above".to_string(), kind: BlockKind::Compare,
                    name: "above".to_string(),
                    ports: vec![
                        inp("port-above-in0", "lhs", ScalarType::I16),
                        inp("port-above-in1", "rhs", ScalarType::I16),
                        PortDescriptor { id: "port-above-out".to_string(), name: "out".to_string(),
                            direction: PortDirection::Out, signal_type: ScalarType::Bool,
                            direct_feedthrough: false },
                    ],
                    parameters: serde_json::json!({ "op": ">=" }) },
                // below = temp_raw <= cut_out
                Block { id: "blk-below".to_string(), kind: BlockKind::Compare,
                    name: "below".to_string(),
                    ports: vec![
                        inp("port-below-in0", "lhs", ScalarType::I16),
                        inp("port-below-in1", "rhs", ScalarType::I16),
                        PortDescriptor { id: "port-below-out".to_string(), name: "out".to_string(),
                            direction: PortDirection::Out, signal_type: ScalarType::Bool,
                            direct_feedthrough: false },
                    ],
                    parameters: serde_json::json!({ "op": "<=" }) },
                // not_valid = !valid
                Block { id: "blk-notvalid".to_string(), kind: BlockKind::BoolNot,
                    name: "not_valid".to_string(),
                    ports: vec![binp("port-nv-in", "in"), bout("port-nv-out", "out")],
                    parameters: serde_json::json!({}) },
                // Constants
                Block { id: "blk-true".to_string(), kind: BlockKind::Constant, name: "TRUE".to_string(),
                    ports: vec![bout("port-true-out", "out")],
                    parameters: serde_json::json!({ "value": true }) },
                Block { id: "blk-false".to_string(), kind: BlockKind::Constant, name: "FALSE".to_string(),
                    ports: vec![bout("port-false-out", "out")],
                    parameters: serde_json::json!({ "value": false }) },
                Block { id: "blk-duty100".to_string(), kind: BlockKind::Constant, name: "duty_100".to_string(),
                    ports: vec![out("port-duty100-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({ "value": 100 }) },
                Block { id: "blk-duty0".to_string(), kind: BlockKind::Constant, name: "duty_0".to_string(),
                    ports: vec![out("port-duty0-out", "out", ScalarType::U8)],
                    parameters: serde_json::json!({ "value": 0 }) },
                // on_hold = below ? false : prev_cmd
                Block { id: "blk-sw-hold".to_string(), kind: BlockKind::Switch, name: "sw_hold".to_string(),
                    ports: vec![binp("port-swh-ctrl","control"), binp("port-swh-true","true_branch"),
                                binp("port-swh-false","false_branch"), bout("port-swh-out","out")],
                    parameters: serde_json::json!({}) },
                // on_unchecked = above ? true : on_hold
                Block { id: "blk-sw-unc".to_string(), kind: BlockKind::Switch, name: "sw_unchecked".to_string(),
                    ports: vec![binp("port-swu-ctrl","control"), binp("port-swu-true","true_branch"),
                                binp("port-swu-false","false_branch"), bout("port-swu-out","out")],
                    parameters: serde_json::json!({}) },
                // on = not_valid ? true : on_unchecked
                Block { id: "blk-sw-on".to_string(), kind: BlockKind::Switch, name: "sw_on".to_string(),
                    ports: vec![binp("port-swon-ctrl","control"), binp("port-swon-true","true_branch"),
                                binp("port-swon-false","false_branch"), bout("port-swon-out","out")],
                    parameters: serde_json::json!({}) },
                // duty = on ? 100 : 0
                Block { id: "blk-sw-duty".to_string(), kind: BlockKind::Switch, name: "sw_duty".to_string(),
                    ports: vec![binp("port-swd-ctrl","control"),
                                inp("port-swd-true","true_branch", ScalarType::U8),
                                inp("port-swd-false","false_branch", ScalarType::U8),
                                out("port-swd-out","out", ScalarType::U8)],
                    parameters: serde_json::json!({}) },
                // Outport
                Block { id: "blk-outport".to_string(), kind: BlockKind::Outport,
                    name: "duty_pct".to_string(),
                    ports: vec![inp("port-duty-in","in", ScalarType::U8)],
                    parameters: serde_json::json!({}) },
            ],
            connections: vec![
                conn("c-temp-above",  "port-temp-out",   "port-above-in0"),
                conn("c-temp-below",  "port-temp-out",   "port-below-in0"),
                conn("c-cutin-above", "port-cutin-out",  "port-above-in1"),
                conn("c-cutout-below","port-cutout-out", "port-below-in1"),
                conn("c-valid-nv",    "port-valid-out",  "port-nv-in"),
                conn("c-prev-swh",    "port-delay-out",  "port-swh-false"),
                conn("c-below-swh",   "port-below-out",  "port-swh-ctrl"),
                conn("c-false-swh",   "port-false-out",  "port-swh-true"),
                conn("c-above-swu",   "port-above-out",  "port-swu-ctrl"),
                conn("c-true-swu",    "port-true-out",   "port-swu-true"),
                conn("c-swh-swu",     "port-swh-out",    "port-swu-false"),
                conn("c-nv-swon",     "port-nv-out",     "port-swon-ctrl"),
                conn("c-true-swon",   "port-true-out",   "port-swon-true"),
                conn("c-swu-swon",    "port-swu-out",    "port-swon-false"),
                conn("c-on-swd",      "port-swon-out",   "port-swd-ctrl"),
                conn("c-100-swd",     "port-duty100-out","port-swd-true"),
                conn("c-0-swd",       "port-duty0-out",  "port-swd-false"),
                conn("c-duty-out",    "port-swd-out",    "port-duty-in"),
                conn("c-on-delay",    "port-swon-out",   "port-delay-in"),
            ],
        }
    }

    /// Build the standard FanLatch calibration snapshot.
    pub fn fan_latch_calibration(cut_in: i16, cut_out: i16) -> CalibrationSnapshot {
        let mut values = std::collections::BTreeMap::new();
        values.insert("cal-cut-in".to_string(),  SignalValue::I16(cut_in));
        values.insert("cal-cut-out".to_string(), SignalValue::I16(cut_out));
        CalibrationSnapshot { revision: format!("rev-{cut_in}-{cut_out}"), values }
    }
}

// ---------------------------------------------------------------------------
// Tests — F05 `primitive-numeric` and F13 `worked-functions`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use super::model_builders::*;
    use crate::calibration::CalibrationSnapshot;
    use crate::schema::types::{Block, BlockKind, Connection, Model, PortDescriptor, PortDirection, ScalarType};
    use crate::validate::validate_model;

    fn empty_cal() -> CalibrationSnapshot {
        CalibrationSnapshot { revision: "empty".to_string(), values: BTreeMap::new() }
    }

    fn one_tick(graph: &IrGraph, inputs: SignalMap, cal: &CalibrationSnapshot) -> SignalValue {
        let mut state = SimState::new();
        tick_step(&mut state, graph, &inputs, cal).expect("tick_step must succeed")
    }

    fn p(id: &str, name: &str, dir: PortDirection, ty: ScalarType, dft: bool) -> PortDescriptor {
        PortDescriptor { id: id.to_string(), name: name.to_string(),
            direction: dir, signal_type: ty, direct_feedthrough: dft }
    }
    fn o(id: &str, name: &str, ty: ScalarType) -> PortDescriptor {
        p(id, name, PortDirection::Out, ty, false)
    }
    fn i_p(id: &str, name: &str, ty: ScalarType) -> PortDescriptor {
        p(id, name, PortDirection::In, ty, true)
    }

    // -----------------------------------------------------------------------
    // F05 — Compare/Switch same-tick feedthrough
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f05_compare_switch_same_tick_feedthrough() {
        // Inport(i16) → Compare(>=50) → Switch(true→100u8, false→0u8) → Outport
        let model = Model {
            id: "m-csw".to_string(), name: "CmpSwitch".to_string(),
            blocks: vec![
                Block { id: "blk-in".to_string(), kind: BlockKind::Inport, name: "x".to_string(),
                    ports: vec![o("p-in-out","out",ScalarType::I16)], parameters: serde_json::json!({}) },
                Block { id: "blk-k50".to_string(), kind: BlockKind::Constant, name: "k50".to_string(),
                    ports: vec![o("p-k50-out","out",ScalarType::I16)], parameters: serde_json::json!({"value":50}) },
                Block { id: "blk-cmp".to_string(), kind: BlockKind::Compare, name: "ge50".to_string(),
                    ports: vec![i_p("p-cmp-in0","lhs",ScalarType::I16),
                                i_p("p-cmp-in1","rhs",ScalarType::I16),
                                p("p-cmp-out","out",PortDirection::Out,ScalarType::Bool,false)],
                    parameters: serde_json::json!({"op":">="}) },
                Block { id: "blk-k100".to_string(), kind: BlockKind::Constant, name: "k100".to_string(),
                    ports: vec![o("p-k100-out","out",ScalarType::U8)], parameters: serde_json::json!({"value":100}) },
                Block { id: "blk-k0".to_string(), kind: BlockKind::Constant, name: "k0".to_string(),
                    ports: vec![o("p-k0-out","out",ScalarType::U8)], parameters: serde_json::json!({"value":0}) },
                Block { id: "blk-sw".to_string(), kind: BlockKind::Switch, name: "sw".to_string(),
                    ports: vec![p("p-sw-ctrl","control",PortDirection::In,ScalarType::Bool,true),
                                i_p("p-sw-true","true_branch",ScalarType::U8),
                                i_p("p-sw-false","false_branch",ScalarType::U8),
                                o("p-sw-out","out",ScalarType::U8)], parameters: serde_json::json!({}) },
                Block { id: "blk-out".to_string(), kind: BlockKind::Outport, name: "result".to_string(),
                    ports: vec![i_p("p-out-in","in",ScalarType::U8)], parameters: serde_json::json!({}) },
            ],
            connections: vec![
                Connection { id: "c1".to_string(), from_port: "p-in-out".to_string(),  to_port: "p-cmp-in0".to_string() },
                Connection { id: "c2".to_string(), from_port: "p-k50-out".to_string(), to_port: "p-cmp-in1".to_string() },
                Connection { id: "c3".to_string(), from_port: "p-cmp-out".to_string(), to_port: "p-sw-ctrl".to_string() },
                Connection { id: "c4".to_string(), from_port: "p-k100-out".to_string(),to_port: "p-sw-true".to_string() },
                Connection { id: "c5".to_string(), from_port: "p-k0-out".to_string(),  to_port: "p-sw-false".to_string() },
                Connection { id: "c6".to_string(), from_port: "p-sw-out".to_string(),  to_port: "p-out-in".to_string() },
            ],
        };

        let graph = validate_model(&model).expect("model must validate");
        let mk = |x: i16| {
            let mut m = BTreeMap::new();
            m.insert("p-in-out".to_string(), SignalValue::I16(x));
            m
        };

        assert_eq!(one_tick(&graph, mk(49), &empty_cal()), SignalValue::U8(0),   "49 < 50 → 0");
        assert_eq!(one_tick(&graph, mk(50), &empty_cal()), SignalValue::U8(100), "50 >= 50 → 100");
        assert_eq!(one_tick(&graph, mk(100),&empty_cal()), SignalValue::U8(100), "100 >= 50 → 100");
    }

    // -----------------------------------------------------------------------
    // F13 — LimitFanDemand
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f13_limit_fan_demand() {
        let graph = validate_model(&limit_fan_demand_model()).expect("LimitFanDemand must validate");
        let cases: &[(i16, u8)] = &[(-5,0),(0,0),(42,42),(100,100),(130,100)];
        for &(input, expected) in cases {
            let mut m = BTreeMap::new();
            m.insert("port-req-out".to_string(), SignalValue::I16(input));
            assert_eq!(one_tick(&graph, m, &empty_cal()), SignalValue::U8(expected),
                "LimitFanDemand({input}) → {expected}");
        }
    }

    // -----------------------------------------------------------------------
    // F13 — FlagAtBit7
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f13_flag_at_bit7() {
        let graph = validate_model(&flag_at_bit7_model()).expect("FlagAtBit7 must validate");
        let cases: &[(u8, bool)] = &[(0x00,false),(0x7F,false),(0x80,true),(0xFF,true)];
        for &(input, expected) in cases {
            let mut m = BTreeMap::new();
            m.insert("port-val-out".to_string(), SignalValue::U8(input));
            assert_eq!(one_tick(&graph, m, &empty_cal()), SignalValue::Bool(expected),
                "FlagAtBit7(0x{input:02X}) → {expected}");
        }
    }

    // -----------------------------------------------------------------------
    // F13 — FanLatch 7-tick trace
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f13_fan_latch_7_ticks() {
        let graph = validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);

        let temps:  &[i16]  = &[870, 900, 880, 850, 870, 880, 840];
        let valids: &[bool]  = &[true,true,true,true,false,true,true];
        let duties: &[u8]    = &[0, 100, 100, 0, 100, 100, 0];

        let mut state = SimState::new();
        for tick in 0..7 {
            let mut inputs = BTreeMap::new();
            inputs.insert("port-temp-out".to_string(),  SignalValue::I16(temps[tick]));
            inputs.insert("port-valid-out".to_string(), SignalValue::Bool(valids[tick]));
            let result = tick_step(&mut state, &graph, &inputs, &cal).expect("tick_step");
            assert_eq!(result, SignalValue::U8(duties[tick]),
                "FanLatch tick {tick}: temp={} valid={} expected duty={}",
                temps[tick], valids[tick], duties[tick]);
        }
        assert_eq!(state.tick, 7);
    }

    // -----------------------------------------------------------------------
    // F13 — Two independent instances (instance isolation)
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f13_fan_latch_two_independent_instances() {
        let graph = validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);

        let temps_a: &[i16] = &[870, 900, 880, 850, 870, 880, 840];
        let valids_a:&[bool] = &[true,true,true,true,false,true,true];
        let duties_a:&[u8]   = &[0, 100, 100, 0, 100, 100, 0];

        // Instance B uses all-on path (different history).
        let temps_b: &[i16] = &[900,900,900,900,900,900,900];
        let valids_b:&[bool] = &[true,true,true,true,true,true,true];

        let mut sa = SimState::new();
        let mut sb = SimState::new();

        for tick in 0..7 {
            // B executes first (interleaved).
            let mut mb = BTreeMap::new();
            mb.insert("port-temp-out".to_string(),  SignalValue::I16(temps_b[tick]));
            mb.insert("port-valid-out".to_string(), SignalValue::Bool(valids_b[tick]));
            tick_step(&mut sb, &graph, &mb, &cal).unwrap();

            // A executes second.
            let mut ma = BTreeMap::new();
            ma.insert("port-temp-out".to_string(),  SignalValue::I16(temps_a[tick]));
            ma.insert("port-valid-out".to_string(), SignalValue::Bool(valids_a[tick]));
            let ra = tick_step(&mut sa, &graph, &ma, &cal).unwrap();

            assert_eq!(ra, SignalValue::U8(duties_a[tick]),
                "Instance A isolation failed at tick {tick}");
        }
    }

    // -----------------------------------------------------------------------
    // F13 — FanLatch reset behavior
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f13_fan_latch_reset_initial_state() {
        let graph = validate_model(&fan_latch_model()).expect("FanLatch must validate");
        let cal = fan_latch_calibration(900, 850);
        let mut state = SimState::new();

        // Advance state.
        {
            let mut m = BTreeMap::new();
            m.insert("port-temp-out".to_string(),  SignalValue::I16(900));
            m.insert("port-valid-out".to_string(), SignalValue::Bool(true));
            tick_step(&mut state, &graph, &m, &cal).unwrap();
        }
        assert_eq!(state.tick, 1);

        // Reset.
        state.reset();
        assert_eq!(state.tick, 0);
        assert!(state.delay_states.is_empty(), "reset must clear delay states");

        // After reset: prev_cmd = initial (false). Temp in hysteresis band → duty = 0.
        {
            let mut m = BTreeMap::new();
            m.insert("port-temp-out".to_string(),  SignalValue::I16(875)); // in [850,900) band
            m.insert("port-valid-out".to_string(), SignalValue::Bool(true));
            let r = tick_step(&mut state, &graph, &m, &cal).unwrap();
            assert_eq!(r, SignalValue::U8(0), "in-band after reset with valid → duty=0 (prev=false)");
        }

        // After reset: invalid sample always → duty = 100.
        state.reset();
        {
            let mut m = BTreeMap::new();
            m.insert("port-temp-out".to_string(),  SignalValue::I16(875));
            m.insert("port-valid-out".to_string(), SignalValue::Bool(false));
            let r = tick_step(&mut state, &graph, &m, &cal).unwrap();
            assert_eq!(r, SignalValue::U8(100), "invalid sample → always duty=100");
        }
    }
}

// ---------------------------------------------------------------------------
// Property-based tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod property_tests {
    use super::*;
    use super::model_builders::*;
    use crate::validate::validate_model;
    use proptest::prelude::*;

    fn build_fan_latch() -> IrGraph {
        validate_model(&fan_latch_model()).expect("FanLatch must validate")
    }

    fn run_alone(graph: &IrGraph, inputs: &[(i16, bool)]) -> Vec<SignalValue> {
        let cal = fan_latch_calibration(900, 850);
        let mut state = SimState::new();
        inputs.iter().map(|&(t, v)| {
            let mut m = BTreeMap::new();
            m.insert("port-temp-out".to_string(),  SignalValue::I16(t));
            m.insert("port-valid-out".to_string(), SignalValue::Bool(v));
            tick_step(&mut state, graph, &m, &cal).unwrap()
        }).collect()
    }

    proptest! {
        /// **Validates: Requirements 17.4**
        ///
        /// Property 3: Instance isolation invariant.
        /// For any interleaved call sequence of two FanLatch instances with
        /// any valid input streams, the trace of instance A equals the trace
        /// of instance A run alone with the same inputs.
        #[test]
        fn p1_property3_instance_isolation(
            temps_a  in prop::collection::vec(any::<i16>(), 1usize..=15),
            valids_a in prop::collection::vec(any::<bool>(), 1usize..=15),
            temps_b  in prop::collection::vec(any::<i16>(), 1usize..=15),
            valids_b in prop::collection::vec(any::<bool>(), 1usize..=15),
        ) {
            let graph = build_fan_latch();
            let cal = fan_latch_calibration(900, 850);
            let n_a = temps_a.len().min(valids_a.len());
            let n_b = temps_b.len().min(valids_b.len());
            let n = n_a.min(n_b);
            let inputs_a: Vec<(i16,bool)> = temps_a[..n].iter().zip(valids_a[..n].iter()).map(|(&t,&v)|(t,v)).collect();
            let inputs_b: Vec<(i16,bool)> = temps_b[..n].iter().zip(valids_b[..n].iter()).map(|(&t,&v)|(t,v)).collect();

            // Run A alone.
            let trace_alone = run_alone(&graph, &inputs_a);

            // Run A and B interleaved (B first).
            let mut sa = SimState::new();
            let mut sb = SimState::new();
            let mut trace_interleaved = Vec::new();

            for tick in 0..n {
                let (tb, vb) = inputs_b[tick];
                let mut mb = BTreeMap::new();
                mb.insert("port-temp-out".to_string(),  SignalValue::I16(tb));
                mb.insert("port-valid-out".to_string(), SignalValue::Bool(vb));
                let _ = tick_step(&mut sb, &graph, &mb, &cal).unwrap();

                let (ta, va) = inputs_a[tick];
                let mut ma = BTreeMap::new();
                ma.insert("port-temp-out".to_string(),  SignalValue::I16(ta));
                ma.insert("port-valid-out".to_string(), SignalValue::Bool(va));
                trace_interleaved.push(tick_step(&mut sa, &graph, &ma, &cal).unwrap());
            }

            prop_assert_eq!(trace_alone.as_slice(), trace_interleaved.as_slice(),
                "Property 3 violation: instance isolation");
        }
    }
}
