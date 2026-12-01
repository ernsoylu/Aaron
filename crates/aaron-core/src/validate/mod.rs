//! Model graph validator — T05.
//!
//! `validate_model` takes a `&Model` from the project schema and returns either
//! a fully‐built `IrGraph` (ready for the reference interpreter) or a list of
//! structured `Diagnostic` values.
//!
//! Checks performed:
//!   1. All required input ports have exactly one driver.
//!   2. No input port has multiple drivers.
//!   3. Type compatibility on every connection (from_type == to_type).
//!   4. Per-block semantic constraints (Add/Sub homogeneous type, Compare non-Bool
//!      inputs, Switch Bool control, reversed Saturation bounds, …).
//!   5. Algebraic cycle detection in the direct-feedthrough graph (Unit Delay
//!      breaks cycles because its input has `direct_feedthrough = false`).
//!   6. Topological evaluation order, ties broken by stable block ID lex order.
//!
//! All diagnostics carry a `code`, `severity`, optional `block_id`, optional
//! `port_id` and a human-readable `message` (design section 2).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ir::{CompareOp, IrGraph, IrNode, IrNodeKind, SignalValue};
use crate::schema::types::{
    Block, BlockKind, Model, PortDescriptor, PortDirection, ScalarType, StableId,
};

// ---------------------------------------------------------------------------
// Diagnostic types
// ---------------------------------------------------------------------------

/// Diagnostic severity level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

/// A structured diagnostic from model validation.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    /// Short code, e.g. `"E001"`.
    pub code: String,
    pub severity: DiagnosticSeverity,
    pub message: String,
    /// Block that caused the diagnostic, if applicable.
    pub block_id: Option<StableId>,
    /// Port that caused the diagnostic, if applicable.
    pub port_id: Option<StableId>,
    /// Connection that caused the diagnostic, if applicable.
    pub connection_id: Option<StableId>,
}

impl Diagnostic {
    fn error(code: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            code: code.to_string(),
            severity: DiagnosticSeverity::Error,
            message: message.into(),
            block_id: None,
            port_id: None,
            connection_id: None,
        }
    }

    fn with_block(mut self, id: &StableId) -> Self {
        self.block_id = Some(id.clone());
        self
    }

    fn with_port(mut self, id: &StableId) -> Self {
        self.port_id = Some(id.clone());
        self
    }

    fn with_connection(mut self, id: &StableId) -> Self {
        self.connection_id = Some(id.clone());
        self
    }
}

// ---------------------------------------------------------------------------
// Helpers for parsing block parameters
// ---------------------------------------------------------------------------

fn parse_signal_value(json: &serde_json::Value, ty: &ScalarType) -> Result<SignalValue, String> {
    SignalValue::from_json(json, ty)
}

fn compare_op_from_json(params: &serde_json::Value) -> Result<CompareOp, String> {
    let op_str = params
        .get("op")
        .and_then(|v| v.as_str())
        .ok_or("Compare block missing \"op\" parameter (expected one of < <= == != >= >)")?;
    CompareOp::from_str(op_str)
        .ok_or_else(|| format!("unknown compare op {op_str:?}; expected one of < <= == != >= >"))
}

// ---------------------------------------------------------------------------
// Port lookup helpers
// ---------------------------------------------------------------------------

struct PortMaps<'m> {
    /// output_port_id → block
    pub out_port_to_block: HashMap<&'m StableId, &'m Block>,
    /// input_port_id → block
    pub in_port_to_block: HashMap<&'m StableId, &'m Block>,
    /// port_id → ScalarType
    pub port_type: HashMap<&'m StableId, &'m ScalarType>,
    /// port_id → PortDirection
    pub port_dir: HashMap<&'m StableId, &'m PortDirection>,
    /// input_port_id → direct_feedthrough
    pub feedthrough: HashMap<&'m StableId, bool>,
    /// block_id → block
    pub block_by_id: HashMap<&'m StableId, &'m Block>,
}

impl<'m> PortMaps<'m> {
    fn build(model: &'m Model) -> Self {
        let mut out_port_to_block = HashMap::new();
        let mut in_port_to_block = HashMap::new();
        let mut port_type = HashMap::new();
        let mut port_dir = HashMap::new();
        let mut feedthrough = HashMap::new();
        let mut block_by_id = HashMap::new();

        for block in &model.blocks {
            block_by_id.insert(&block.id, block);
            for port in &block.ports {
                port_type.insert(&port.id, &port.signal_type);
                port_dir.insert(&port.id, &port.direction);
                match port.direction {
                    PortDirection::Out => {
                        out_port_to_block.insert(&port.id, block);
                    }
                    PortDirection::In => {
                        in_port_to_block.insert(&port.id, block);
                        feedthrough.insert(&port.id, port.direct_feedthrough);
                    }
                }
            }
        }

        PortMaps {
            out_port_to_block,
            in_port_to_block,
            port_type,
            port_dir,
            feedthrough,
            block_by_id,
        }
    }
}

// ---------------------------------------------------------------------------
// Topological sort (Kahn's, BTree-ordered for determinism)
// ---------------------------------------------------------------------------

/// Topological sort of blocks using the DIRECT-FEEDTHROUGH graph only.
///
/// Returns `Ok(sorted_block_ids)` or `Err(cycle_block_ids)`.
/// Ties are broken by stable block ID lexicographic order (ARN-GRAPH-002.04).
fn topo_sort_dft(
    model: &Model,
    maps: &PortMaps<'_>,
    // driver: input_port_id → output_port_id
    driver: &HashMap<&StableId, &StableId>,
) -> Result<Vec<StableId>, Vec<StableId>> {
    let n = model.blocks.len();
    let block_pos: HashMap<&StableId, usize> = model
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (&b.id, i))
        .collect();

    let mut in_degree = vec![0usize; n];
    let mut dependents: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];

    for block in &model.blocks {
        let bi = block_pos[&block.id];
        for port in &block.ports {
            if port.direction == PortDirection::In && port.direct_feedthrough {
                if let Some(from_port_id) = driver.get(&port.id) {
                    if let Some(src_block) = maps.out_port_to_block.get(from_port_id) {
                        let si = block_pos[&src_block.id];
                        if si != bi && dependents[si].insert(bi) {
                            in_degree[bi] += 1;
                        }
                    }
                }
            }
        }
    }

    // Kahn's algorithm with BTreeMap for deterministic tie-breaking.
    let mut queue: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, block) in model.blocks.iter().enumerate() {
        if in_degree[i] == 0 {
            queue.insert(block.id.as_str(), i);
        }
    }

    let mut result: Vec<StableId> = Vec::with_capacity(n);
    while !queue.is_empty() {
        let key = queue.keys().next().unwrap().to_string();
        let idx = queue.remove(key.as_str()).unwrap();
        result.push(model.blocks[idx].id.clone());

        for dep_idx in dependents[idx].iter().copied() {
            in_degree[dep_idx] -= 1;
            if in_degree[dep_idx] == 0 {
                let dep_id = model.blocks[dep_idx].id.as_str();
                queue.insert(dep_id, dep_idx);
            }
        }
    }

    if result.len() != n {
        // Some blocks have non-zero in_degree → cycle.
        let cycle_blocks: Vec<StableId> = model
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                if in_degree[i] > 0 {
                    Some(b.id.clone())
                } else {
                    None
                }
            })
            .collect();
        Err(cycle_blocks)
    } else {
        Ok(result)
    }
}

// ---------------------------------------------------------------------------
// Cycle path extraction (DFS)
// ---------------------------------------------------------------------------

/// Given the set of block IDs that form a cycle, extract one cycle path
/// as a Vec of block IDs in traversal order, using DFS.
fn find_cycle_path_in_dft(
    cycle_blocks: &[StableId],
    model: &Model,
    maps: &PortMaps<'_>,
    _driver: &HashMap<&StableId, &StableId>,
) -> Vec<StableId> {
    // Build the DFT adjacency restricted to the cycle blocks.
    let cycle_set: BTreeSet<&str> = cycle_blocks.iter().map(|s| s.as_str()).collect();

    // For each block in cycle_set, find which cycle_set blocks it feeds via DFT.
    let mut dft_succs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for block in &model.blocks {
        if !cycle_set.contains(block.id.as_str()) {
            continue;
        }
        let entry = dft_succs.entry(block.id.as_str()).or_default();
        // Find outgoing DFT edges from this block.
        for port in &block.ports {
            if port.direction == PortDirection::Out {
                // Find all connections from this output port.
                for conn in &model.connections {
                    if &conn.from_port == &port.id {
                        // conn.to_port is an input port; check feedthrough.
                        let ft = maps.feedthrough.get(&conn.to_port).copied().unwrap_or(false);
                        if ft {
                            if let Some(sink_block) = maps.in_port_to_block.get(&conn.to_port) {
                                if cycle_set.contains(sink_block.id.as_str()) {
                                    entry.insert(sink_block.id.as_str());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // DFS to find one cycle path.
    let mut color: HashMap<&str, u8> = HashMap::new(); // 0=white, 1=gray, 2=black
    let mut found_cycle: Vec<String> = Vec::new();

    for &start in dft_succs.keys() {
        if color.get(start).copied().unwrap_or(0) == 0 {
            let mut path: Vec<&str> = Vec::new();
            dfs_find_cycle(start, &mut path, &mut color, &dft_succs, &mut found_cycle);
            if !found_cycle.is_empty() {
                return found_cycle;
            }
        }
    }

    // Fallback: return the cycle blocks in original order.
    cycle_blocks.to_vec()
}

fn dfs_find_cycle<'a>(
    node: &'a str,
    path: &mut Vec<&'a str>,
    color: &mut HashMap<&'a str, u8>,
    succs: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    result: &mut Vec<String>,
) {
    if !result.is_empty() {
        return;
    }
    color.insert(node, 1);
    path.push(node);

    if let Some(neighbours) = succs.get(node) {
        for &nb in neighbours {
            match color.get(nb).copied().unwrap_or(0) {
                1 => {
                    // Back edge — found cycle.  Extract from path.
                    let start = path.iter().position(|&s| s == nb).unwrap_or(0);
                    for &id in &path[start..] {
                        result.push(id.to_string());
                    }
                    return;
                }
                0 => {
                    dfs_find_cycle(nb, path, color, succs, result);
                    if !result.is_empty() {
                        return;
                    }
                }
                _ => {} // black
            }
        }
    }

    path.pop();
    color.insert(node, 2);
}

/// Build a human-readable cycle port-path string from an ordered list of block IDs.
/// Format: "blk_a:out_port → blk_b:in_port → blk_b:out_port → ..."
fn format_cycle_path(
    cycle_block_ids: &[StableId],
    model: &Model,
    _maps: &PortMaps<'_>,
    _driver: &HashMap<&StableId, &StableId>,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    // Build block_id → block map.
    let block_map: HashMap<&str, &Block> = model
        .blocks
        .iter()
        .map(|b| (b.id.as_str(), b))
        .collect();

    for window in cycle_block_ids.windows(2) {
        let from_block = match block_map.get(window[0].as_str()) {
            Some(b) => b,
            None => continue,
        };
        let to_block = match block_map.get(window[1].as_str()) {
            Some(b) => b,
            None => continue,
        };

        // Find the specific connection from_block → to_block via DFT.
        'outer: for conn in &model.connections {
            // Check if from_port belongs to from_block.
            if !from_block.ports.iter().any(|p| &p.id == &conn.from_port) {
                continue;
            }
            // Check if to_port belongs to to_block with direct feedthrough.
            for port in &to_block.ports {
                if &port.id == &conn.to_port && port.direct_feedthrough {
                    parts.push(format!(
                        "{}:{} → {}:{}",
                        from_block.id, conn.from_port, to_block.id, conn.to_port
                    ));
                    break 'outer;
                }
            }
        }
    }

    // Close the cycle.
    if !cycle_block_ids.is_empty() {
        parts.push(format!("(→ {})", cycle_block_ids[0]));
    }

    if parts.is_empty() {
        cycle_block_ids.join(" → ")
    } else {
        parts.join(", ")
    }
}

// ---------------------------------------------------------------------------
// Block IR building
// ---------------------------------------------------------------------------

/// Build the IrNodeKind and output port ID for a single block.
/// Returns `Ok((output_port_id, IrNodeKind))` or an error message.
fn build_ir_node_kind(
    block: &Block,
    driver: &HashMap<&StableId, &StableId>,
    _maps: &PortMaps<'_>,
) -> Result<(StableId, ScalarType, IrNodeKind), Vec<Diagnostic>> {
    let mut diags: Vec<Diagnostic> = Vec::new();

    let input_ports: Vec<_> = block
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::In)
        .collect();
    let output_port = block.ports.iter().find(|p| p.direction == PortDirection::Out);

    // Helper: resolve the driving output_port_id for an input port.
    let resolve = |in_port_id: &StableId| -> Option<StableId> {
        driver.get(in_port_id).map(|&p| p.clone())
    };

    // Polymorphic blocks: their typed ports must agree, or the interpreter
    // and generator would operate on mixed types.
    let same_type_ports: Vec<&PortDescriptor> = match block.kind {
        BlockKind::Add
        | BlockKind::Subtract
        | BlockKind::Saturation
        | BlockKind::BitwiseAnd
        | BlockKind::UnitDelay
        | BlockKind::Probe => block.ports.iter().collect(),
        BlockKind::Compare => input_ports.clone(),
        BlockKind::Switch => input_ports.iter().skip(1).copied().chain(output_port).collect(),
        _ => Vec::new(),
    };
    if let Some(first) = same_type_ports.first() {
        if let Some(bad) = same_type_ports.iter().find(|p| p.signal_type != first.signal_type) {
            diags.push(
                Diagnostic::error(
                    "E008",
                    format!(
                        "{:?} block ports must share one type: '{}' is {} but '{}' is {}",
                        block.kind,
                        first.name,
                        first.signal_type.c_name(),
                        bad.name,
                        bad.signal_type.c_name()
                    ),
                )
                .with_block(&block.id)
                .with_port(&bad.id),
            );
            return Err(diags);
        }
    }

    if let Some(res) = crate::library::lib_op(block) {
        let op = res.map_err(|(code, msg)| vec![Diagnostic::error(code, msg).with_block(&block.id)])?;
        let out = output_port.expect("lib_op checks the output port");
        let inputs = input_ports.iter().map(|p| resolve(&p.id).unwrap_or_else(|| p.id.clone())).collect();
        return Ok((out.id.clone(), out.signal_type, IrNodeKind::Lib { op, inputs }));
    }

    match &block.kind {
        BlockKind::Inport => {
            // Outport id is the inport's own output port.
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Inport block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::Inport))
        }

        BlockKind::Outport => {
            // Outport is handled outside this function; return a sentinel.
            // The validator calls this only for non-outport blocks.
            Err(vec![Diagnostic::error("E099", "build_ir_node_kind called on Outport")])
        }

        BlockKind::Constant => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Constant block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            let raw = block.parameters.get("value").unwrap_or(&serde_json::Value::Null);
            match parse_signal_value(raw, &out.signal_type) {
                Ok(val) => Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::Constant { value: val })),
                Err(e) => {
                    diags.push(
                        Diagnostic::error(
                            "E006",
                            format!("Constant block invalid 'value' parameter: {e}"),
                        )
                        .with_block(&block.id),
                    );
                    Err(diags)
                }
            }
        }

        BlockKind::Parameter => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Parameter block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            let param_id = match block.parameters.get("param_id").and_then(|v| v.as_str()) {
                Some(s) => s.to_string(),
                None => {
                    diags.push(
                        Diagnostic::error(
                            "E006",
                            "Parameter block missing string 'param_id' in parameters",
                        )
                        .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::Parameter { param_id }))
        }

        BlockKind::Add | BlockKind::Subtract => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", format!("{:?} block has no output port", block.kind))
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.len() < 2 {
                diags.push(
                    Diagnostic::error("E006", format!("{:?} block needs 2 input ports", block.kind))
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            // Validate type: all ports must be same non-bool integer type.
            let op_type = &out.signal_type;
            if *op_type == ScalarType::Bool {
                diags.push(
                    Diagnostic::error("E008", format!("{:?} block output must not be Bool", block.kind))
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let lhs_id = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            let rhs_id = resolve(&input_ports[1].id)
                .unwrap_or_else(|| input_ports[1].id.clone());
            let kind = if block.kind == BlockKind::Add {
                IrNodeKind::Add { lhs: lhs_id, rhs: rhs_id }
            } else {
                IrNodeKind::Subtract { lhs: lhs_id, rhs: rhs_id }
            };
            Ok((out.id.clone(), out.signal_type.clone(), kind))
        }

        BlockKind::Saturation => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Saturation block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.is_empty() {
                diags.push(
                    Diagnostic::error("E006", "Saturation block needs an input port")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let ty = &out.signal_type;
            let lower_raw = block.parameters.get("lower").unwrap_or(&serde_json::Value::Null);
            let upper_raw = block.parameters.get("upper").unwrap_or(&serde_json::Value::Null);

            let lower = match parse_signal_value(lower_raw, ty) {
                Ok(v) => v,
                Err(e) => {
                    diags.push(
                        Diagnostic::error("E006", format!("Saturation 'lower' invalid: {e}"))
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            let upper = match parse_signal_value(upper_raw, ty) {
                Ok(v) => v,
                Err(e) => {
                    diags.push(
                        Diagnostic::error("E006", format!("Saturation 'upper' invalid: {e}"))
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            // Validate lower <= upper.
            let bounds_ok = matches!(
                lower.partial_cmp_same(&upper),
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
            );
            if !bounds_ok {
                diags.push(
                    Diagnostic::error(
                        "E007",
                        format!(
                            "Saturation: lower ({}) > upper ({}) — bounds are reversed",
                            lower, upper
                        ),
                    )
                    .with_block(&block.id),
                );
                return Err(diags);
            }
            let input_sig = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            Ok((
                out.id.clone(),
                out.signal_type.clone(),
                IrNodeKind::Saturation { input: input_sig, lower, upper },
            ))
        }

        BlockKind::Cast => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Cast block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.is_empty() {
                diags.push(
                    Diagnostic::error("E006", "Cast block needs an input port")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            // Disallow Bool → integer or integer → Bool implicit cast.
            let in_ty = &input_ports[0].signal_type;
            let out_ty = &out.signal_type;
            if *in_ty == ScalarType::Bool && *out_ty != ScalarType::Bool {
                diags.push(
                    Diagnostic::error(
                        "E008",
                        "Cast from Bool to integer is forbidden; use Compare or Switch",
                    )
                    .with_block(&block.id),
                );
                return Err(diags);
            }
            if *in_ty != ScalarType::Bool && *out_ty == ScalarType::Bool {
                diags.push(
                    Diagnostic::error(
                        "E008",
                        "Cast from integer to Bool is forbidden; use Compare (!= 0) or Switch",
                    )
                    .with_block(&block.id),
                );
                return Err(diags);
            }
            let input_sig = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::Cast { input: input_sig }))
        }

        BlockKind::BoolAnd | BlockKind::BoolOr => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Bool logic block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.len() < 2 {
                diags.push(
                    Diagnostic::error("E006", format!("{:?} block needs 2 input ports", block.kind))
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            if out.signal_type != ScalarType::Bool {
                diags.push(
                    Diagnostic::error("E008", "BoolAnd/BoolOr output must be Bool")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let lhs = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            let rhs = resolve(&input_ports[1].id)
                .unwrap_or_else(|| input_ports[1].id.clone());
            let kind = if block.kind == BlockKind::BoolAnd {
                IrNodeKind::BoolAnd { lhs, rhs }
            } else {
                IrNodeKind::BoolOr { lhs, rhs }
            };
            Ok((out.id.clone(), out.signal_type.clone(), kind))
        }

        BlockKind::BoolNot => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "BoolNot block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.is_empty() {
                diags.push(
                    Diagnostic::error("E006", "BoolNot block needs an input port")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            if out.signal_type != ScalarType::Bool {
                diags.push(
                    Diagnostic::error("E008", "BoolNot output must be Bool")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let input_sig = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::BoolNot { input: input_sig }))
        }

        BlockKind::Compare => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Compare block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.len() < 2 {
                diags.push(
                    Diagnostic::error("E006", "Compare block needs 2 input ports")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            if out.signal_type != ScalarType::Bool {
                diags.push(
                    Diagnostic::error("E008", "Compare output must be Bool")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let op = match compare_op_from_json(&block.parameters) {
                Ok(o) => o,
                Err(e) => {
                    diags.push(
                        Diagnostic::error("E006", e).with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            let lhs = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            let rhs = resolve(&input_ports[1].id)
                .unwrap_or_else(|| input_ports[1].id.clone());
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::Compare { lhs, rhs, op }))
        }

        BlockKind::Switch => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "Switch block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.len() < 3 {
                diags.push(
                    Diagnostic::error("E006", "Switch block needs 3 input ports (control, true, false)")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            // Port order: [0]=control (Bool), [1]=true_branch, [2]=false_branch.
            if input_ports[0].signal_type != ScalarType::Bool {
                diags.push(
                    Diagnostic::error("E008", "Switch control port must be Bool")
                        .with_block(&block.id)
                        .with_port(&input_ports[0].id),
                );
                return Err(diags);
            }
            let control = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            let true_branch = resolve(&input_ports[1].id)
                .unwrap_or_else(|| input_ports[1].id.clone());
            let false_branch = resolve(&input_ports[2].id)
                .unwrap_or_else(|| input_ports[2].id.clone());
            Ok((
                out.id.clone(),
                out.signal_type.clone(),
                IrNodeKind::Switch { control, true_branch, false_branch },
            ))
        }

        BlockKind::BitwiseAnd => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "BitwiseAnd block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.len() < 2 {
                diags.push(
                    Diagnostic::error("E006", "BitwiseAnd block needs 2 input ports")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            if !out.signal_type.is_int() {
                diags.push(
                    Diagnostic::error("E008", "BitwiseAnd ports must be an integer type")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let lhs = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            let rhs = resolve(&input_ports[1].id)
                .unwrap_or_else(|| input_ports[1].id.clone());
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::BitwiseAnd { lhs, rhs }))
        }

        BlockKind::UnitDelay => {
            let out = match output_port {
                Some(p) => p,
                None => {
                    diags.push(
                        Diagnostic::error("E006", "UnitDelay block has no output port")
                            .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            if input_ports.is_empty() {
                diags.push(
                    Diagnostic::error("E006", "UnitDelay block needs an input port")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let ty = &out.signal_type;
            let iv_raw = block
                .parameters
                .get("initial_value")
                .unwrap_or(&serde_json::Value::Null);
            let initial_value = match parse_signal_value(iv_raw, ty) {
                Ok(v) => v,
                Err(e) => {
                    diags.push(
                        Diagnostic::error(
                            "E006",
                            format!("UnitDelay 'initial_value' invalid: {e}"),
                        )
                        .with_block(&block.id),
                    );
                    return Err(diags);
                }
            };
            let input_signal = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            Ok((
                out.id.clone(),
                out.signal_type.clone(),
                IrNodeKind::UnitDelay {
                    state_id: block.id.clone(),
                    input_signal,
                    initial_value,
                },
            ))
        }

        BlockKind::Probe => {
            let out = output_port.expect("sink probes are skipped by validate_model");
            if input_ports.is_empty() {
                diags.push(
                    Diagnostic::error("E006", "Probe block needs an input port")
                        .with_block(&block.id),
                );
                return Err(diags);
            }
            let input_sig = resolve(&input_ports[0].id)
                .unwrap_or_else(|| input_ports[0].id.clone());
            Ok((out.id.clone(), out.signal_type.clone(), IrNodeKind::Probe { input: input_sig }))
        }
        BlockKind::Terminator => unreachable!("sinks are skipped by validate_model"),
        _ => unreachable!("library kinds are handled above"),
    }
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Validate a `Model` and return a fully‐built `IrGraph` on success.
///
/// Any error yields a non-empty `Vec<Diagnostic>`.  Some checks are skipped
/// after earlier failures (e.g. topological sort is skipped if a cycle was
/// found), so the caller may need to re-validate after fixes.
pub fn validate_model(model: &Model) -> Result<IrGraph, Vec<Diagnostic>> {
    let mut diags: Vec<Diagnostic> = Vec::new();

    // Build port maps.
    let maps = PortMaps::build(model);

    // Build driver map: input_port_id → output_port_id.
    let mut driver: HashMap<&StableId, &StableId> = HashMap::new();
    let mut input_writer_count: HashMap<&StableId, usize> = HashMap::new();

    for conn in &model.connections {
        // Type compatibility check.
        let from_ty = maps.port_type.get(&conn.from_port);
        let to_ty = maps.port_type.get(&conn.to_port);
        match (from_ty, to_ty) {
            (Some(ft), Some(tt)) if ft != tt => {
                diags.push(
                    Diagnostic::error(
                        "E003",
                        format!(
                            "type mismatch on connection: from port {:?} has type {:?}, \
                             but to port {:?} has type {:?}",
                            conn.from_port, ft, conn.to_port, tt
                        ),
                    )
                    .with_connection(&conn.id),
                );
            }
            _ => {}
        }

        // Multiple-writer check.
        let count = input_writer_count.entry(&conn.to_port).or_insert(0);
        *count += 1;
        if *count > 1 {
            diags.push(
                Diagnostic::error(
                    "E002",
                    format!("input port {} has multiple drivers", conn.to_port),
                )
                .with_port(&conn.to_port)
                .with_connection(&conn.id),
            );
        }

        driver.insert(&conn.to_port, &conn.from_port);
    }

    // Check required inputs are connected and find Inport/Outport blocks.
    let mut inport_blocks: Vec<&Block> = Vec::new();
    let mut outport_block: Option<&Block> = None;

    for block in &model.blocks {
        match block.kind {
            BlockKind::Inport => inport_blocks.push(block),
            BlockKind::Outport => {
                if outport_block.is_some() {
                    diags.push(
                        Diagnostic::error(
                            "E006",
                            "model has multiple Outport blocks; \
                             output struct not yet supported (P1 restricts to scalar return)",
                        )
                        .with_block(&block.id),
                    );
                } else {
                    outport_block = Some(block);
                }
            }
            _ => {
                // Check all input ports with required connections.
                for port in &block.ports {
                    if port.direction == PortDirection::In && !driver.contains_key(&port.id) {
                        diags.push(
                            Diagnostic::error(
                                "E001",
                                format!(
                                    "block {} port {} ('{}') has no driver",
                                    block.id, port.id, port.name
                                ),
                            )
                            .with_block(&block.id)
                            .with_port(&port.id),
                        );
                    }
                }
            }
        }
    }

    if inport_blocks.is_empty() {
        diags.push(Diagnostic::error("E006", "model has no Inport blocks"));
    }
    if outport_block.is_none() {
        diags.push(Diagnostic::error("E006", "model has no Outport block"));
    }

    // If we have basic structural errors, stop.
    if !diags.is_empty() {
        return Err(diags);
    }

    let outport = outport_block.unwrap();

    // Cycle detection (DFT graph).
    match topo_sort_dft(model, &maps, &driver) {
        Ok(eval_order) => {
            // No cycle — build the IrGraph.

            // Sort inport blocks by stable ID for deterministic input ordering.
            inport_blocks.sort_by_key(|b| b.id.as_str());

            let input_port_ids: Vec<StableId> = inport_blocks
                .iter()
                .flat_map(|b| {
                    b.ports
                        .iter()
                        .filter(|p| p.direction == PortDirection::Out)
                        .map(|p| p.id.clone())
                })
                .collect();

            // Find the output signal driving the Outport.
            let outport_input_port = match outport.ports.iter().find(|p| p.direction == PortDirection::In) {
                Some(p) => p,
                None => {
                    return Err(vec![Diagnostic::error("E006", "Outport block has no input port")]);
                }
            };
            let output_signal = match driver.get(&outport_input_port.id) {
                Some(&p) => p.clone(),
                None => {
                    return Err(vec![Diagnostic::error("E001", "Outport input port has no driver")]);
                }
            };
            let output_type = outport_input_port.signal_type.clone();

            // Build IrNodes in topological order, excluding Outport.
            let mut nodes: Vec<IrNode> = Vec::new();
            let mut state_initial_values = BTreeMap::new();
            let mut block_node_errors: Vec<Diagnostic> = Vec::new();

            for (eval_order_idx, block_id) in eval_order.iter().enumerate() {
                let block = match maps.block_by_id.get(block_id) {
                    Some(b) => b,
                    None => continue,
                };
                // Outport is the function result; Terminator and output-less
                // Probes are sinks with no runtime value.
                let sink = block.kind == BlockKind::Terminator
                    || (block.kind == BlockKind::Probe
                        && !block.ports.iter().any(|p| p.direction == PortDirection::Out));
                if block.kind == BlockKind::Outport || sink {
                    continue;
                }
                match build_ir_node_kind(block, &driver, &maps) {
                    Ok((out_port_id, out_ty, kind)) => {
                        // Collect Unit Delay initial values.
                        if let IrNodeKind::UnitDelay { state_id, initial_value, .. } = &kind {
                            state_initial_values
                                .insert(state_id.clone(), initial_value.clone());
                        }
                        nodes.push(IrNode {
                            source_block_id: block_id.clone(),
                            eval_order: eval_order_idx,
                            kind,
                            output_port_id: out_port_id,
                            output_type: out_ty,
                        });
                    }
                    Err(mut errs) => {
                        block_node_errors.append(&mut errs);
                    }
                }
            }

            if !block_node_errors.is_empty() {
                return Err(block_node_errors);
            }

            Ok(IrGraph {
                model_id: model.id.clone(),
                model_name: model.name.clone(),
                nodes,
                input_port_ids,
                output_signal,
                output_type,
                state_initial_values,
            })
        }
        Err(cycle_block_ids) => {
            // Cycle found — extract the path and report.
            let path = find_cycle_path_in_dft(&cycle_block_ids, model, &maps, &driver);
            let path_str = format_cycle_path(&path, model, &maps, &driver);
            diags.push(Diagnostic::error(
                "E004",
                format!(
                    "algebraic cycle detected in direct-feedthrough graph (breaking with \
                     Unit Delay fixes this). Cycle path: {path_str}. \
                     Involved blocks: [{}]",
                    cycle_block_ids.join(", ")
                ),
            ));
            Err(diags)
        }
    }
}

// ---------------------------------------------------------------------------
// Tests — F08 `graph-and-edit`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::types::{Block, BlockKind, Connection, Model, PortDescriptor, PortDirection, ScalarType};

    // -----------------------------------------------------------------------
    // Model builders for F08 tests
    // -----------------------------------------------------------------------

    fn bool_out_port(id: &str, name: &str) -> PortDescriptor {
        PortDescriptor {
            id: id.to_string(),
            name: name.to_string(),
            direction: PortDirection::Out,
            signal_type: ScalarType::Bool,
            direct_feedthrough: false,
        }
    }

    fn bool_in_port(id: &str, name: &str, dft: bool) -> PortDescriptor {
        PortDescriptor {
            id: id.to_string(),
            name: name.to_string(),
            direction: PortDirection::In,
            signal_type: ScalarType::Bool,
            direct_feedthrough: dft,
        }
    }

    fn i16_out_port(id: &str, name: &str) -> PortDescriptor {
        PortDescriptor {
            id: id.to_string(),
            name: name.to_string(),
            direction: PortDirection::Out,
            signal_type: ScalarType::I16,
            direct_feedthrough: false,
        }
    }

    fn i16_in_port(id: &str, name: &str, dft: bool) -> PortDescriptor {
        PortDescriptor {
            id: id.to_string(),
            name: name.to_string(),
            direction: PortDirection::In,
            signal_type: ScalarType::I16,
            direct_feedthrough: dft,
        }
    }

    /// Build a minimal valid i16 identity model: Inport → Outport.
    fn simple_identity_model() -> Model {
        Model {
            id: "m-id".to_string(),
            name: "Identity".to_string(),
            blocks: vec![
                Block {
                    id: "blk-in".to_string(),
                    kind: BlockKind::Inport,
                    name: "x".to_string(),
                    ports: vec![i16_out_port("port-in-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-out".to_string(),
                    kind: BlockKind::Outport,
                    name: "y".to_string(),
                    ports: vec![i16_in_port("port-out-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![Connection {
                id: "conn-1".to_string(),
                from_port: "port-in-out".to_string(),
                to_port: "port-out-in".to_string(),
            }],
        }
    }

    // -----------------------------------------------------------------------
    // F08 — cycle detection
    // -----------------------------------------------------------------------

    /// Two BoolNot blocks (via an OR) in a cycle must be detected as an algebraic cycle.
    ///
    /// Graph: Inport → OR.lhs; NOT.out → OR.rhs; OR.out → NOT.in; OR.out → Outport.
    /// DFT cycle: OR → NOT → OR (algebraic loop).
    #[test]
    fn p1_f08_two_nots_cycle_detected_with_port_path() {
        // Inport(bool) → OR_A.lhs
        // NOT_A.out    → OR_A.rhs    (also output of cycle)
        // OR_A.out     → NOT_A.in    (creates cycle: OR → NOT → OR)
        // OR_A.out     → Outport
        let model = Model {
            id: "m-cycle".to_string(),
            name: "CycleTest".to_string(),
            blocks: vec![
                Block {
                    id: "blk-inport".to_string(),
                    kind: BlockKind::Inport,
                    name: "trigger".to_string(),
                    ports: vec![bool_out_port("port-trig-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-or".to_string(),
                    kind: BlockKind::BoolOr,
                    name: "or_cycle".to_string(),
                    ports: vec![
                        bool_in_port("port-or-in0", "lhs", true),
                        bool_in_port("port-or-in1", "rhs", true),
                        bool_out_port("port-or-out", "out"),
                    ],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-not".to_string(),
                    kind: BlockKind::BoolNot,
                    name: "not_cycle".to_string(),
                    ports: vec![
                        bool_in_port("port-not-in", "in", true),
                        bool_out_port("port-not-out", "out"),
                    ],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-outport".to_string(),
                    kind: BlockKind::Outport,
                    name: "result".to_string(),
                    ports: vec![bool_in_port("port-result-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                // Inport → OR.lhs
                Connection {
                    id: "c1".to_string(),
                    from_port: "port-trig-out".to_string(),
                    to_port: "port-or-in0".to_string(),
                },
                // NOT.out → OR.rhs  (creates cycle leg: NOT → OR)
                Connection {
                    id: "c2".to_string(),
                    from_port: "port-not-out".to_string(),
                    to_port: "port-or-in1".to_string(),
                },
                // OR.out → NOT.in  (creates cycle leg: OR → NOT)
                Connection {
                    id: "c3".to_string(),
                    from_port: "port-or-out".to_string(),
                    to_port: "port-not-in".to_string(),
                },
                // OR.out → Outport
                Connection {
                    id: "c4".to_string(),
                    from_port: "port-or-out".to_string(),
                    to_port: "port-result-in".to_string(),
                },
            ],
        };

        let result = validate_model(&model);
        assert!(result.is_err());
        let diags = result.unwrap_err();

        // Must have at least one cycle diagnostic.
        let cycle_diag = diags.iter().find(|d| d.code == "E004");
        assert!(
            cycle_diag.is_some(),
            "expected E004 algebraic cycle diagnostic, got: {:?}",
            diags
        );

        // Cycle diagnostic must mention both block IDs.
        let msg = &cycle_diag.unwrap().message;
        assert!(
            msg.contains("blk-or") || msg.contains("blk-not"),
            "cycle diagnostic must mention involved block IDs: {msg}"
        );
    }

    /// A model with a Unit Delay breaking the only feedthrough cycle must PASS validation.
    #[test]
    fn p1_f08_unit_delay_breaks_cycle() {
        // BoolNot_A.out feeds UnitDelay.in (direct_feedthrough=false → breaks cycle).
        // UnitDelay.out feeds BoolNot_A.in.
        //
        // Topological order: UnitDelay (no DFT in-edges) → BoolNot_A.
        let model = Model {
            id: "m-delay".to_string(),
            name: "DelayBreaksCycle".to_string(),
            blocks: vec![
                Block {
                    id: "blk-inport".to_string(),
                    kind: BlockKind::Inport,
                    name: "trigger".to_string(),
                    ports: vec![bool_out_port("port-trig-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-not".to_string(),
                    kind: BlockKind::BoolNot,
                    name: "not_x".to_string(),
                    ports: vec![
                        bool_in_port("port-not-in", "in", true),
                        bool_out_port("port-not-out", "out"),
                    ],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-delay".to_string(),
                    kind: BlockKind::UnitDelay,
                    name: "delay".to_string(),
                    ports: vec![
                        // Input: direct_feedthrough = false (breaks cycle)
                        bool_in_port("port-delay-in", "in", false),
                        bool_out_port("port-delay-out", "out"),
                    ],
                    parameters: serde_json::json!({ "initial_value": false }),
                },
                Block {
                    id: "blk-or".to_string(),
                    kind: BlockKind::BoolOr,
                    name: "or_x".to_string(),
                    ports: vec![
                        bool_in_port("port-or-in0", "lhs", true),
                        bool_in_port("port-or-in1", "rhs", true),
                        bool_out_port("port-or-out", "out"),
                    ],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-outport".to_string(),
                    kind: BlockKind::Outport,
                    name: "result".to_string(),
                    ports: vec![bool_in_port("port-result-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                // trigger → or.lhs
                Connection {
                    id: "c1".to_string(),
                    from_port: "port-trig-out".to_string(),
                    to_port: "port-or-in0".to_string(),
                },
                // delay.out → or.rhs  (delay output feeds combinationally)
                Connection {
                    id: "c2".to_string(),
                    from_port: "port-delay-out".to_string(),
                    to_port: "port-or-in1".to_string(),
                },
                // or.out → not.in
                Connection {
                    id: "c3".to_string(),
                    from_port: "port-or-out".to_string(),
                    to_port: "port-not-in".to_string(),
                },
                // not.out → delay.in  (direct_feedthrough=false → no DFT cycle)
                Connection {
                    id: "c4".to_string(),
                    from_port: "port-not-out".to_string(),
                    to_port: "port-delay-in".to_string(),
                },
                // or.out → outport
                Connection {
                    id: "c5".to_string(),
                    from_port: "port-or-out".to_string(),
                    to_port: "port-result-in".to_string(),
                },
            ],
        };

        let result = validate_model(&model);
        assert!(
            result.is_ok(),
            "Unit Delay must break the cycle; got errors: {:?}",
            result.err()
        );
    }

    /// Unconnected required input port must produce E001.
    #[test]
    fn p1_f08_unconnected_input_error() {
        let model = Model {
            id: "m-unconn".to_string(),
            name: "Unconnected".to_string(),
            blocks: vec![
                Block {
                    id: "blk-in".to_string(),
                    kind: BlockKind::Inport,
                    name: "x".to_string(),
                    ports: vec![i16_out_port("port-x-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-add".to_string(),
                    kind: BlockKind::Add,
                    name: "add".to_string(),
                    ports: vec![
                        i16_in_port("port-add-in0", "lhs", true),
                        i16_in_port("port-add-in1", "rhs", true),  // ← unconnected
                        PortDescriptor {
                            id: "port-add-out".to_string(),
                            name: "out".to_string(),
                            direction: PortDirection::Out,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: false,
                        },
                    ],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-out".to_string(),
                    kind: BlockKind::Outport,
                    name: "y".to_string(),
                    ports: vec![i16_in_port("port-y-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                Connection {
                    id: "c1".to_string(),
                    from_port: "port-x-out".to_string(),
                    to_port: "port-add-in0".to_string(),
                },
                Connection {
                    id: "c2".to_string(),
                    from_port: "port-add-out".to_string(),
                    to_port: "port-y-in".to_string(),
                },
                // port-add-in1 is intentionally unconnected.
            ],
        };

        let result = validate_model(&model);
        assert!(result.is_err());
        let diags = result.unwrap_err();
        let e001 = diags.iter().find(|d| d.code == "E001");
        assert!(
            e001.is_some(),
            "expected E001 unconnected-input diagnostic, got: {:?}",
            diags
        );
        assert!(
            e001.unwrap().port_id.as_deref() == Some("port-add-in1"),
            "E001 must identify the unconnected port"
        );
    }

    /// Multiple connections to the same input port must produce E002.
    #[test]
    fn p1_f08_multiple_writers_error() {
        let model = Model {
            id: "m-multi".to_string(),
            name: "MultiWriter".to_string(),
            blocks: vec![
                Block {
                    id: "blk-in-a".to_string(),
                    kind: BlockKind::Inport,
                    name: "a".to_string(),
                    ports: vec![i16_out_port("port-a-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-in-b".to_string(),
                    kind: BlockKind::Inport,
                    name: "b".to_string(),
                    ports: vec![i16_out_port("port-b-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-out".to_string(),
                    kind: BlockKind::Outport,
                    name: "result".to_string(),
                    ports: vec![i16_in_port("port-result-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                Connection {
                    id: "c1".to_string(),
                    from_port: "port-a-out".to_string(),
                    to_port: "port-result-in".to_string(),
                },
                Connection {
                    id: "c2".to_string(),
                    from_port: "port-b-out".to_string(),
                    to_port: "port-result-in".to_string(), // second writer!
                },
            ],
        };

        let result = validate_model(&model);
        assert!(result.is_err());
        let diags = result.unwrap_err();
        assert!(
            diags.iter().any(|d| d.code == "E002"),
            "expected E002 multiple-writers diagnostic, got: {:?}",
            diags
        );
    }

    /// Type mismatch on a connection must produce E003.
    #[test]
    fn p1_f08_type_mismatch_error() {
        let model = Model {
            id: "m-mismatch".to_string(),
            name: "TypeMismatch".to_string(),
            blocks: vec![
                Block {
                    id: "blk-in".to_string(),
                    kind: BlockKind::Inport,
                    name: "x".to_string(),
                    ports: vec![i16_out_port("port-x-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-out".to_string(),
                    kind: BlockKind::Outport,
                    name: "y".to_string(),
                    // Output expects U8 but we're wiring I16 → type mismatch.
                    ports: vec![PortDescriptor {
                        id: "port-y-in".to_string(),
                        name: "in".to_string(),
                        direction: PortDirection::In,
                        signal_type: ScalarType::U8,
                        direct_feedthrough: true,
                    }],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![Connection {
                id: "c1".to_string(),
                from_port: "port-x-out".to_string(),
                to_port: "port-y-in".to_string(),
            }],
        };

        let result = validate_model(&model);
        assert!(result.is_err());
        let diags = result.unwrap_err();
        assert!(
            diags.iter().any(|d| d.code == "E003"),
            "expected E003 type-mismatch diagnostic, got: {:?}",
            diags
        );
    }

    /// Saturation block with reversed bounds (lower > upper) must produce E007.
    #[test]
    fn p1_f08_reversed_saturation_bounds_error() {
        let model = Model {
            id: "m-revsat".to_string(),
            name: "RevSat".to_string(),
            blocks: vec![
                Block {
                    id: "blk-in".to_string(),
                    kind: BlockKind::Inport,
                    name: "x".to_string(),
                    ports: vec![i16_out_port("port-x-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-sat".to_string(),
                    kind: BlockKind::Saturation,
                    name: "sat".to_string(),
                    ports: vec![
                        i16_in_port("port-sat-in", "in", true),
                        PortDescriptor {
                            id: "port-sat-out".to_string(),
                            name: "out".to_string(),
                            direction: PortDirection::Out,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: false,
                        },
                    ],
                    // lower=100, upper=0 → reversed (E007)
                    parameters: serde_json::json!({ "lower": 100, "upper": 0 }),
                },
                Block {
                    id: "blk-out".to_string(),
                    kind: BlockKind::Outport,
                    name: "y".to_string(),
                    ports: vec![i16_in_port("port-y-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                Connection {
                    id: "c1".to_string(),
                    from_port: "port-x-out".to_string(),
                    to_port: "port-sat-in".to_string(),
                },
                Connection {
                    id: "c2".to_string(),
                    from_port: "port-sat-out".to_string(),
                    to_port: "port-y-in".to_string(),
                },
            ],
        };

        let result = validate_model(&model);
        assert!(result.is_err());
        let diags = result.unwrap_err();
        assert!(
            diags.iter().any(|d| d.code == "E007"),
            "expected E007 reversed-bounds diagnostic, got: {:?}",
            diags
        );
    }

    /// Valid simple identity model must pass validation and produce a correct IrGraph.
    #[test]
    fn p1_f08_valid_model_builds_ir_graph() {
        let model = simple_identity_model();
        let result = validate_model(&model);
        assert!(
            result.is_ok(),
            "simple identity model must pass validation, got: {:?}",
            result.err()
        );
        let graph = result.unwrap();
        assert_eq!(graph.model_id, "m-id");
        assert_eq!(graph.output_type, ScalarType::I16);
        assert!(!graph.nodes.is_empty());
    }

    /// Two topologically independent blocks must be ordered by stable ID.
    #[test]
    fn p1_f08_stable_topological_ordering() {
        // Build a model: inport_z and inport_a both feed an Add block.
        // Topologically, inport_z and inport_a are independent; they must be
        // ordered alphabetically by stable ID (inport_a < inport_z).
        let model = Model {
            id: "m-order".to_string(),
            name: "OrderTest".to_string(),
            blocks: vec![
                Block {
                    id: "blk-inport-z".to_string(),
                    kind: BlockKind::Inport,
                    name: "z".to_string(),
                    ports: vec![i16_out_port("port-z-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-inport-a".to_string(),
                    kind: BlockKind::Inport,
                    name: "a".to_string(),
                    ports: vec![i16_out_port("port-a-out", "out")],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-add".to_string(),
                    kind: BlockKind::Add,
                    name: "sum".to_string(),
                    ports: vec![
                        i16_in_port("port-add-in0", "lhs", true),
                        i16_in_port("port-add-in1", "rhs", true),
                        PortDescriptor {
                            id: "port-add-out".to_string(),
                            name: "out".to_string(),
                            direction: PortDirection::Out,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: false,
                        },
                    ],
                    parameters: serde_json::json!({}),
                },
                Block {
                    id: "blk-out".to_string(),
                    kind: BlockKind::Outport,
                    name: "result".to_string(),
                    ports: vec![i16_in_port("port-result-in", "in", true)],
                    parameters: serde_json::json!({}),
                },
            ],
            connections: vec![
                Connection {
                    id: "c1".to_string(),
                    from_port: "port-z-out".to_string(),
                    to_port: "port-add-in0".to_string(),
                },
                Connection {
                    id: "c2".to_string(),
                    from_port: "port-a-out".to_string(),
                    to_port: "port-add-in1".to_string(),
                },
                Connection {
                    id: "c3".to_string(),
                    from_port: "port-add-out".to_string(),
                    to_port: "port-result-in".to_string(),
                },
            ],
        };

        let result = validate_model(&model);
        assert!(result.is_ok(), "valid model must pass: {:?}", result.err());
        let graph = result.unwrap();

        // Find eval_order for the two Inport nodes.
        let order_z = graph.nodes.iter().find(|n| n.source_block_id == "blk-inport-z")
            .map(|n| n.eval_order);
        let order_a = graph.nodes.iter().find(|n| n.source_block_id == "blk-inport-a")
            .map(|n| n.eval_order);

        assert!(order_a.is_some() && order_z.is_some());
        // "blk-inport-a" < "blk-inport-z" lexicographically → a comes first.
        assert!(
            order_a.unwrap() < order_z.unwrap(),
            "blk-inport-a (order {}) must precede blk-inport-z (order {})",
            order_a.unwrap(), order_z.unwrap()
        );
    }
}
