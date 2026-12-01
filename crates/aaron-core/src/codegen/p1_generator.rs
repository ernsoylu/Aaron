//! Full P1 C code generator.
//!
//! T07: Extends the P0 generator to support all P1 block kinds:
//! Constant, Parameter, Saturation, Cast, BoolAnd/Or/Not, Compare, Switch,
//! BitwiseAnd, UnitDelay and Probe.
//!
//! **Pure functions** (no UnitDelay) are emitted as scalar-return C11 functions.
//! **Stateful functions** (with UnitDelay) are emitted with caller-owned struct
//! interfaces (`_Init` + `_Step`) per design section 6.
//!
//! Design rules followed:
//! - Widen before evaluate, saturate before narrow (ARN-EMIT-002.03).
//! - Explicit parentheses preserve operator grouping (ARN-EMIT-002).
//! - Every statement carries `/* aaron:<block_id> */` source-map comment.
//! - `_Static_assert` for target assumptions (ARN-EMIT-002.02).
//! - DFT-aware topological sort (UnitDelay input DFT=false breaks feedback).
//! - Layout-independent: only semantic model data drives emission (ARN-EDIT-001.09).
//! - Deterministic: same model → byte-identical source (ARN-CGEN-001.07).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use sha2::{Digest as _, Sha256};

use crate::schema::fingerprint::{BuildFingerprint, SemanticDigest};
use crate::schema::types::{BlockKind, Model, PortDirection, ScalarType, StableId};
use crate::ir::SignalValue;
use super::ctypes::{c_literal, emit_arith, emit_cast, emit_static_asserts, used_types};

// ── Error type ──────────────────────────────────────────────────────────────

/// Errors from the P1 C generator.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum P1GeneratorError {
    #[error("invalid C symbol '{name}': {reason}")]
    InvalidSymbol { name: String, reason: String },

    #[error("block {block_id}: unsupported kind {kind} for P1 generation")]
    UnsupportedBlock { block_id: String, kind: String },

    #[error("block {block_id}: required input port '{port_name}' has no driver")]
    UnconnectedInput { block_id: String, port_name: String },

    #[error("block {block_id}: missing required parameter '{key}'")]
    MissingParameter { block_id: String, key: String },

    #[error("model has no inport blocks; cannot generate a function")]
    NoInports,

    #[error("model has no outport blocks; cannot generate a function")]
    NoOutports,

    #[error("combinational cycle detected in model graph")]
    GraphCycle,

    /// The model fails `validate_model`: C is only generated for models the
    /// reference interpreter can simulate (MIL/C parity).
    #[error("model is not valid: {0}")]
    InvalidModel(String),
}

// ── Generated bundle ─────────────────────────────────────────────────────────

/// Full P1 generation output: source, header, harness skeleton and identities.
pub struct GeneratedP1Bundle {
    /// C source file text (`<FunctionName>.c`).
    pub source: String,
    /// C header file text (`<FunctionName>.h`).
    pub header: String,
    /// Typed C harness skeleton (`<FunctionName>_harness.c`).
    pub harness_skeleton: String,
    /// Function (or family) name: matches `model.name`.
    pub function_name: String,
    /// SHA-256 of the source text bytes.
    pub source_digest: SemanticDigest,
    /// SHA-256 of the header text bytes.
    pub header_digest: SemanticDigest,
    /// SHA-256 of the harness skeleton text bytes.
    pub harness_digest: SemanticDigest,
    /// Build_Fingerprint manifest (compiler fields left None; populated after compile).
    pub build_fingerprint_manifest: BuildFingerprint,
    /// SHA-256 of the canonical JSON of `build_fingerprint_manifest`.
    pub build_fingerprint_digest: SemanticDigest,
    /// True if the function has Unit Delay state (stateful function profile).
    pub is_stateful: bool,
}

// ── C reserved keywords (C11 + common macros) ────────────────────────────────

/// C11 keywords and reserved names that cannot be used as Aaron function names.
const C11_RESERVED: &[&str] = &[
    // C11 keywords
    "auto", "break", "case", "char", "const", "continue", "default", "do",
    "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline",
    "int", "long", "register", "restrict", "return", "short", "signed", "sizeof",
    "static", "struct", "switch", "typedef", "union", "unsigned", "void",
    "volatile", "while",
    // C11 keyword extensions
    "_Alignas", "_Alignof", "_Atomic", "_Bool", "_Complex", "_Generic",
    "_Imaginary", "_Noreturn", "_Static_assert", "_Thread_local",
    // <stdbool.h> macros
    "bool", "true", "false",
    // <stdint.h> types
    "int8_t", "int16_t", "int32_t", "int64_t",
    "uint8_t", "uint16_t", "uint32_t", "uint64_t",
    "intptr_t", "uintptr_t", "ptrdiff_t", "size_t",
    // <limits.h> macros
    "NULL", "INT8_MIN", "INT8_MAX", "INT16_MIN", "INT16_MAX", "INT32_MIN",
    "INT32_MAX", "INT64_MIN", "INT64_MAX", "UINT8_MAX", "UINT16_MAX",
    "UINT32_MAX", "UINT64_MAX", "CHAR_BIT", "INT_MIN", "INT_MAX",
];

/// Validate that `name` is a legal C11 identifier and not a reserved keyword/macro.
///
/// Returns `Ok(())` on success, or `Err(message)` explaining the problem.
pub fn validate_c_symbol(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("C symbol name must not be empty".to_string());
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_alphabetic() && first != '_' {
        return Err(format!(
            "C symbol '{}' must start with a letter or underscore (got '{}')",
            name, first
        ));
    }
    for c in chars {
        if !c.is_ascii_alphanumeric() && c != '_' {
            return Err(format!(
                "C symbol '{}' contains invalid character '{}' (only letters, digits, underscores)",
                name, c
            ));
        }
    }
    if C11_RESERVED.contains(&name) {
        return Err(format!(
            "C symbol '{}' is a reserved C11 keyword or standard library macro",
            name
        ));
    }
    Ok(())
}

// ── String helpers ───────────────────────────────────────────────────────────

/// Convert an Aaron name to a C identifier fragment: every character outside
/// `[A-Za-z0-9_]` becomes `_` (so `my-name` → `my_name`, `Unit Delay` →
/// `Unit_Delay`). Untrusted project text can never reach C source as tokens.
pub fn c_ident(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) { format!("_{s}") } else { s }
}

/// Clone of `model` whose block names are unique, valid C identifiers.
///
/// Block names become C locals (`<name>_out`, `<name>_tmp`), parameters and
/// struct fields, so two blocks named `Add` (the web editor's default label)
/// would emit duplicate definitions. Blocks are visited in stable-ID order; the
/// first keeps `c_ident(name)`, later clashes get `_2`, `_3`, … Reserved C
/// words are suffixed the same way. Already-unique names are unchanged, so
/// existing projects generate byte-identical C. Idempotent.
pub fn with_unique_c_names(model: &Model) -> Model {
    let mut m = model.clone();
    let mut order: Vec<usize> = (0..m.blocks.len()).collect();
    order.sort_by(|&a, &b| m.blocks[a].id.cmp(&m.blocks[b].id));

    // Every emitted name plus its derived locals; a candidate must clash with none.
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let forms = |n: &str| [n.to_string(), format!("{n}_out"), format!("{n}_tmp")];
    for i in order {
        let base = match c_ident(&m.blocks[i].name) {
            s if s.is_empty() => "blk".to_string(),
            s => s,
        };
        let name = (1..)
            .map(|k| if k == 1 { base.clone() } else { format!("{base}_{k}") })
            .find(|n| validate_c_symbol(n).is_ok() && forms(n).iter().all(|f| !taken.contains(f)))
            .expect("unbounded suffix search always finds a free name");
        taken.extend(forms(&name));
        m.blocks[i].name = name;
    }
    m
}

/// Reject IDs that cannot be embedded verbatim in `/* aaron:<id> */`
/// source-map comments (e.g. an ID containing `*/` would end the comment and
/// inject C). Allowed: `[A-Za-z0-9_.:-]`.
pub fn check_source_map_ids(model: &Model) -> Result<(), String> {
    let ok = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c));
    std::iter::once(model.id.as_str())
        .chain(model.blocks.iter().map(|b| b.id.as_str()))
        .find(|id| !ok(id))
        .map_or(Ok(()), |id| Err(format!("ID '{id}' contains characters outside [A-Za-z0-9_.:-]")))
}

/// C type name for a ScalarType.
fn c_type_name(ty: &ScalarType) -> &'static str {
    ty.c_name()
}

/// SHA-256 digest of a string.
fn sha256_of(text: &str) -> SemanticDigest {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    SemanticDigest {
        algorithm: "sha256".to_string(),
        hex: format!("{:x}", h.finalize()),
    }
}

/// Format a JSON parameter as a C literal of type `ty` (absent → zero/false).
fn format_c_literal(value: &serde_json::Value, ty: &ScalarType) -> Result<String, String> {
    let v = if value.is_null() {
        SignalValue::default_for(ty)
    } else {
        SignalValue::from_json(value, ty)?
    };
    Ok(c_literal(&v))
}

/// `format_c_literal`, reporting a bad parameter against `block_id`.
fn param_literal(
    block_id: &StableId,
    param: &str,
    value: &serde_json::Value,
    ty: &ScalarType,
) -> Result<String, P1GeneratorError> {
    format_c_literal(value, ty).map_err(|e| P1GeneratorError::UnsupportedBlock {
        block_id: block_id.clone(),
        kind: format!("parameter '{param}': {e}"),
    })
}

// ── DFT-aware topological sort ───────────────────────────────────────────────

/// Topological sort that only counts `direct_feedthrough=true` input ports as
/// cycle edges. This correctly places UnitDelay blocks before the blocks that
/// use their saved output, without creating a false cycle through the
/// UnitDelay's DFT=false input.
fn topo_sort_dft_aware(model: &Model) -> Result<Vec<StableId>, P1GeneratorError> {
    // port → owning block
    let mut port_to_block: HashMap<&StableId, &StableId> = HashMap::new();
    for block in &model.blocks {
        for port in &block.ports {
            port_to_block.insert(&port.id, &block.id);
        }
    }

    // input port → driving output port
    let mut driver: HashMap<&StableId, &StableId> = HashMap::new();
    for conn in &model.connections {
        driver.insert(&conn.to_port, &conn.from_port);
    }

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
            // KEY CHANGE: skip DFT=false inputs (e.g. UnitDelay input)
            if port.direction == PortDirection::In && port.direct_feedthrough {
                if let Some(from_port) = driver.get(&port.id) {
                    if let Some(&src_id) = port_to_block.get(from_port) {
                        let si = block_pos[src_id];
                        if si != bi && dependents[si].insert(bi) {
                            in_degree[bi] += 1;
                        }
                    }
                }
            }
        }
    }

    // Kahn's with stable-ID tiebreaking for determinism (ARN-GRAPH-002.04)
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
                queue.insert(model.blocks[dep_idx].id.as_str(), dep_idx);
            }
        }
    }

    if result.len() != n {
        return Err(P1GeneratorError::GraphCycle);
    }
    Ok(result)
}

// ── Port lookup helpers ───────────────────────────────────────────────────────

use crate::schema::types::Block;
use crate::schema::types::PortDescriptor;

/// Find an input port on a block by its `name` field.
fn find_in_by_name<'b>(block: &'b Block, name: &str) -> Option<&'b PortDescriptor> {
    block
        .ports
        .iter()
        .find(|p| p.direction == PortDirection::In && p.name == name)
}

/// Return all input ports of a block in definition order.
fn all_inputs(block: &Block) -> Vec<&PortDescriptor> {
    block
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::In)
        .collect()
}

/// Return the single output port of a block.
fn single_output(block: &Block) -> Option<&PortDescriptor> {
    block
        .ports
        .iter()
        .find(|p| p.direction == PortDirection::Out)
}

// ── Resolve input signal variable ─────────────────────────────────────────────

/// Return the C variable name for the signal driving `in_port_id`.
fn resolve_var(
    in_port_id: &StableId,
    block_id: &str,
    port_name: &str,
    driver: &HashMap<&StableId, &StableId>,
    port_var: &HashMap<StableId, String>,
) -> Result<String, P1GeneratorError> {
    let from_port = driver.get(in_port_id).ok_or_else(|| P1GeneratorError::UnconnectedInput {
        block_id: block_id.to_string(),
        port_name: port_name.to_string(),
    })?;
    port_var.get(*from_port).cloned().ok_or_else(|| P1GeneratorError::UnconnectedInput {
        block_id: block_id.to_string(),
        port_name: format!("{port_name} (driver output port {from_port})"),
    })
}

// ── Single block C emission ───────────────────────────────────────────────────

/// Emit C code for one block; appends to `out` and inserts new entry into `port_var`.
///
/// Blocks that are pre-seeded (Inport in pure, Parameter/UnitDelay in stateful)
/// are skipped silently.
#[allow(clippy::too_many_arguments)]
fn emit_one_block(
    block: &Block,
    _is_stateful: bool,
    is_outport_struct: bool, // true → stateful function writes to `out->field`
    port_var: &mut HashMap<StableId, String>,
    driver: &HashMap<&StableId, &StableId>,
    out: &mut String,
) -> Result<(), P1GeneratorError> {
    let cname = c_ident(&block.name);
    let bid = &block.id;

    match &block.kind {
        // --- Pre-seeded: nothing to emit ---
        BlockKind::Inport | BlockKind::Parameter => {
            // port_var already contains these; skip
        }
        BlockKind::UnitDelay => {
            // UnitDelay output pre-seeded in phase 1 of _Step; skip here
        }

        // --- Outport ---
        BlockKind::Outport => {
            let in_port = find_in_by_name(block, "in")
                .or_else(|| all_inputs(block).into_iter().next())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput {
                    block_id: bid.clone(),
                    port_name: "in".to_string(),
                })?;
            let var = resolve_var(&in_port.id, bid, &in_port.name, driver, port_var)?;

            if is_outport_struct {
                let field = cname.clone();
                out.push_str(&format!(
                    "    out->{field} = {var}; /* aaron:{bid} */\n"
                ));
            } else {
                out.push_str(&format!(
                    "    return {var}; /* aaron:{bid} */\n"
                ));
            }
        }

        // --- Constant ---
        BlockKind::Constant => {
            let out_port = single_output(block).ok_or_else(|| P1GeneratorError::UnsupportedBlock {
                block_id: bid.clone(),
                kind: "Constant with no output port".to_string(),
            })?;
            let ty = &out_port.signal_type;
            let val_json = block.parameters.get("value").unwrap_or(&serde_json::Value::Null);
            let lit = param_literal(bid, "value", val_json, ty)?;
            let cty = c_type_name(ty);
            let var_name = format!("{cname}_out");

            out.push_str(&format!(
                "    /* aaron:{bid} */\n    {cty} {var_name} = {lit};\n"
            ));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- Add ---
        BlockKind::Add => {
            let inputs = all_inputs(block);
            if inputs.len() < 2 {
                return Err(P1GeneratorError::UnconnectedInput {
                    block_id: bid.clone(),
                    port_name: "rhs".to_string(),
                });
            }
            let lhs_var = resolve_var(&inputs[0].id, bid, "lhs", driver, port_var)?;
            let rhs_var = resolve_var(&inputs[1].id, bid, "rhs", driver, port_var)?;

            emit_arith_block(block, '+', &lhs_var, &rhs_var, port_var, out);
        }

        // --- Subtract ---
        BlockKind::Subtract => {
            let inputs = all_inputs(block);
            if inputs.len() < 2 {
                return Err(P1GeneratorError::UnconnectedInput {
                    block_id: bid.clone(),
                    port_name: "rhs".to_string(),
                });
            }
            let lhs_var = resolve_var(&inputs[0].id, bid, "minuend", driver, port_var)?;
            let rhs_var = resolve_var(&inputs[1].id, bid, "subtrahend", driver, port_var)?;

            emit_arith_block(block, '-', &lhs_var, &rhs_var, port_var, out);
        }

        // --- Saturation ---
        BlockKind::Saturation => {
            let in_port = find_in_by_name(block, "in")
                .or_else(|| all_inputs(block).into_iter().next())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput {
                    block_id: bid.clone(),
                    port_name: "in".to_string(),
                })?;
            let in_var = resolve_var(&in_port.id, bid, "in", driver, port_var)?;

            let out_port = single_output(block).unwrap();
            let ty = &out_port.signal_type;
            let narrow = c_type_name(ty);
            let var_name = format!("{cname}_out");

            let lower_json = block
                .parameters
                .get("lower")
                .unwrap_or(&serde_json::Value::Null);
            let upper_json = block
                .parameters
                .get("upper")
                .unwrap_or(&serde_json::Value::Null);
            let lo_lit = param_literal(bid, "lower", lower_json, ty)?;
            let hi_lit = param_literal(bid, "upper", upper_json, ty)?;
            // Skip a bound equal to the type's own limit: the test is vacuous
            // and `x < 0` on an unsigned type trips -Wtype-limits.
            let is_type_limit = |lit: &str, pick: fn((i128, i128)) -> i128| {
                ty.int_range().is_some_and(|r| {
                    lit == c_literal(&SignalValue::from_i128_saturating(pick(r), *ty))
                })
            };
            let mut expr = String::new();
            if !is_type_limit(&lo_lit, |r| r.0) {
                expr.push_str(&format!("({in_var} < {lo_lit}) ? {lo_lit} : "));
            }
            if !is_type_limit(&hi_lit, |r| r.1) {
                expr.push_str(&format!("({in_var} > {hi_lit}) ? {hi_lit} : "));
            }
            expr.push_str(&in_var);

            out.push_str(&format!("    /* aaron:{bid} */\n"));
            out.push_str(&format!("    {narrow} {var_name} = {expr};\n"));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- Cast ---
        BlockKind::Cast => {
            let in_port = find_in_by_name(block, "in")
                .or_else(|| all_inputs(block).into_iter().next())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput {
                    block_id: bid.clone(),
                    port_name: "in".to_string(),
                })?;
            let in_var = resolve_var(&in_port.id, bid, "in", driver, port_var)?;
            let src_ty = &in_port.signal_type;

            let out_port = single_output(block).unwrap();
            let dst_ty = &out_port.signal_type;
            let dst_narrow = c_type_name(dst_ty);
            let var_name = format!("{cname}_out");

            let tmp = format!("{cname}_tmp");
            let (decl, expr) = emit_cast(*src_ty, *dst_ty, &in_var, &tmp).ok_or_else(|| {
                P1GeneratorError::UnsupportedBlock {
                    block_id: bid.clone(),
                    kind: format!("Cast {:?} → {:?}", src_ty, dst_ty),
                }
            })?;
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            if let Some(d) = decl {
                out.push_str(&format!("    {d}\n"));
            }
            out.push_str(&format!("    {dst_narrow} {var_name} = {expr};\n"));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- BoolAnd ---
        BlockKind::BoolAnd => {
            let lhs_port = find_in_by_name(block, "lhs")
                .or_else(|| all_inputs(block).first().copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "lhs".to_string() })?;
            let rhs_port = find_in_by_name(block, "rhs")
                .or_else(|| all_inputs(block).get(1).copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "rhs".to_string() })?;
            let lhs_var = resolve_var(&lhs_port.id, bid, "lhs", driver, port_var)?;
            let rhs_var = resolve_var(&rhs_port.id, bid, "rhs", driver, port_var)?;
            let out_port = single_output(block).unwrap();
            let var_name = format!("{cname}_out");
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            out.push_str(&format!("    bool {var_name} = ({lhs_var} && {rhs_var});\n"));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- BoolOr ---
        BlockKind::BoolOr => {
            let lhs_port = find_in_by_name(block, "lhs")
                .or_else(|| all_inputs(block).first().copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "lhs".to_string() })?;
            let rhs_port = find_in_by_name(block, "rhs")
                .or_else(|| all_inputs(block).get(1).copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "rhs".to_string() })?;
            let lhs_var = resolve_var(&lhs_port.id, bid, "lhs", driver, port_var)?;
            let rhs_var = resolve_var(&rhs_port.id, bid, "rhs", driver, port_var)?;
            let out_port = single_output(block).unwrap();
            let var_name = format!("{cname}_out");
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            out.push_str(&format!("    bool {var_name} = ({lhs_var} || {rhs_var});\n"));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- BoolNot ---
        BlockKind::BoolNot => {
            let in_port = find_in_by_name(block, "in")
                .or_else(|| all_inputs(block).into_iter().next())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "in".to_string() })?;
            let in_var = resolve_var(&in_port.id, bid, "in", driver, port_var)?;
            let out_port = single_output(block).unwrap();
            let var_name = format!("{cname}_out");
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            out.push_str(&format!("    bool {var_name} = (!{in_var});\n"));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- Compare ---
        BlockKind::Compare => {
            let lhs_port = find_in_by_name(block, "lhs")
                .or_else(|| all_inputs(block).first().copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "lhs".to_string() })?;
            let rhs_port = find_in_by_name(block, "rhs")
                .or_else(|| all_inputs(block).get(1).copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "rhs".to_string() })?;
            let lhs_var = resolve_var(&lhs_port.id, bid, "lhs", driver, port_var)?;
            let rhs_var = resolve_var(&rhs_port.id, bid, "rhs", driver, port_var)?;
            let op_str = block
                .parameters
                .get("op")
                .and_then(|v| v.as_str())
                .unwrap_or("!=");
            // Allowlist: the op is emitted verbatim as a C operator.
            if !matches!(op_str, "<" | "<=" | "==" | "!=" | ">=" | ">") {
                return Err(P1GeneratorError::UnsupportedBlock {
                    block_id: bid.clone(),
                    kind: format!("Compare with op {op_str:?} (allowed: < <= == != >= >)"),
                });
            }
            let out_port = single_output(block).unwrap();
            let var_name = format!("{cname}_out");
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            out.push_str(&format!(
                "    bool {var_name} = ({lhs_var} {op_str} {rhs_var});\n"
            ));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- Switch ---
        BlockKind::Switch => {
            // By name, else by position [control, true, false] like the
            // validator (the editor names the branches true_in/false_in).
            let inputs = all_inputs(block);
            let pick = |name: &str, idx: usize| {
                find_in_by_name(block, name)
                    .or_else(|| inputs.get(idx).copied())
                    .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: name.to_string() })
            };
            let ctrl_port = pick("control", 0)?;
            let true_port = pick("true_branch", 1)?;
            let false_port = pick("false_branch", 2)?;
            let ctrl_var  = resolve_var(&ctrl_port.id,  bid, "control",      driver, port_var)?;
            let true_var  = resolve_var(&true_port.id,  bid, "true_branch",  driver, port_var)?;
            let false_var = resolve_var(&false_port.id, bid, "false_branch", driver, port_var)?;
            let out_port = single_output(block).unwrap();
            let ty = &out_port.signal_type;
            let narrow = c_type_name(ty);
            let var_name = format!("{cname}_out");
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            out.push_str(&format!(
                "    {narrow} {var_name} = ({ctrl_var} ? {true_var} : {false_var});\n"
            ));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- BitwiseAnd ---
        BlockKind::BitwiseAnd => {
            let lhs_port = find_in_by_name(block, "lhs")
                .or_else(|| all_inputs(block).first().copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "lhs".to_string() })?;
            let rhs_port = find_in_by_name(block, "rhs")
                .or_else(|| all_inputs(block).get(1).copied())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "rhs".to_string() })?;
            let lhs_var = resolve_var(&lhs_port.id, bid, "lhs", driver, port_var)?;
            let rhs_var = resolve_var(&rhs_port.id, bid, "rhs", driver, port_var)?;
            let out_port = single_output(block).unwrap();
            let var_name = format!("{cname}_out");
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            let t = c_type_name(&out_port.signal_type);
            out.push_str(&format!(
                "    {t} {var_name} = (({t})({lhs_var}) & ({t})({rhs_var}));\n"
            ));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- Probe (passthrough, excluded from production generation) ---
        BlockKind::Probe if single_output(block).is_none() => {} // sink probe
        BlockKind::Terminator => {}
        BlockKind::Probe => {
            let in_port = find_in_by_name(block, "in")
                .or_else(|| all_inputs(block).into_iter().next())
                .ok_or_else(|| P1GeneratorError::UnconnectedInput { block_id: bid.clone(), port_name: "in".to_string() })?;
            let in_var = resolve_var(&in_port.id, bid, "in", driver, port_var)?;
            let out_port = single_output(block).unwrap();
            let ty = &out_port.signal_type;
            let narrow = c_type_name(ty);
            let var_name = format!("{cname}_out");
            // Probe is a passthrough; production emission excludes scope logic.
            out.push_str(&format!("    /* aaron:{bid} probe passthrough */\n"));
            out.push_str(&format!("    {narrow} {var_name} = {in_var};\n"));
            port_var.insert(out_port.id.clone(), var_name);
        }

        // --- Library blocks (see crate::library) ---
        _ => {
            let op = lib_op_of(block)?;
            let out_port = single_output(block).unwrap();
            let ty = out_port.signal_type;
            let in_vars = if op.feedthrough() { lib_inputs(block, driver, port_var)? } else { Vec::new() };
            let var_name = format!("{cname}_out");
            let (decls, expr) = op.emit(ty, &in_vars, &lib_state_slots(block, &op), &format!("{cname}_tmp"));
            out.push_str(&format!("    /* aaron:{bid} */\n"));
            for d in decls {
                out.push_str(&format!("    {d}\n"));
            }
            out.push_str(&format!("    {} {var_name} = {expr};\n", ty.c_name()));
            port_var.insert(out_port.id.clone(), var_name);
        }
    }
    Ok(())
}

fn lib_op_of(block: &Block) -> Result<crate::library::LibOp, P1GeneratorError> {
    match crate::library::lib_op(block) {
        Some(Ok(op)) => Ok(op),
        Some(Err((_, msg))) => Err(P1GeneratorError::UnsupportedBlock { block_id: block.id.clone(), kind: msg }),
        None => Err(P1GeneratorError::UnsupportedBlock { block_id: block.id.clone(), kind: format!("{:?}", block.kind) }),
    }
}

fn lib_inputs(
    block: &Block,
    driver: &HashMap<&StableId, &StableId>,
    port_var: &HashMap<StableId, String>,
) -> Result<Vec<String>, P1GeneratorError> {
    all_inputs(block).iter().map(|p| resolve_var(&p.id, &block.id, &p.name, driver, port_var)).collect()
}

/// `state->{name}_s{i}` lvalues of a library block's state slots.
fn lib_state_slots(block: &Block, op: &crate::library::LibOp) -> Vec<String> {
    (0..op.init_state().len()).map(|i| format!("state->{}_s{i}", c_ident(&block.name))).collect()
}

/// Stateful library blocks sorted by block ID, with their parsed op.
fn sorted_lib_states(model: &Model) -> Vec<(&Block, crate::library::LibOp)> {
    let mut v: Vec<_> = model.blocks.iter()
        .filter_map(|b| match crate::library::lib_op(b) {
            Some(Ok(op)) if !op.init_state().is_empty() => Some((b, op)),
            _ => None,
        })
        .collect();
    v.sort_by_key(|(b, _)| b.id.as_str());
    v
}

/// Emit an Add/Subtract block (`op` is `+` or `-`) into `out`.
fn emit_arith_block(
    block: &Block,
    op: char,
    lhs_var: &str,
    rhs_var: &str,
    port_var: &mut HashMap<StableId, String>,
    out: &mut String,
) {
    let cname = c_ident(&block.name);
    let out_port = single_output(block).unwrap();
    let ty = out_port.signal_type;
    let var_name = format!("{cname}_out");
    let (decl, expr) = emit_arith(ty, op, lhs_var, rhs_var, &format!("{cname}_tmp"));
    out.push_str(&format!("    /* aaron:{bid} */\n", bid = block.id));
    if let Some(d) = decl {
        out.push_str(&format!("    {d}\n"));
    }
    out.push_str(&format!("    {} {var_name} = {expr};\n", ty.c_name()));
    port_var.insert(out_port.id.clone(), var_name);
}

// ── Profile detection ────────────────────────────────────────────────────────

#[derive(Debug)]
struct FunctionProfile {
    is_stateful: bool,
    has_cal: bool,
}

fn detect_profile(model: &Model) -> FunctionProfile {
    let has_cal = model.blocks.iter().any(|b| b.kind == BlockKind::Parameter);
    // Calibration is passed as a `_Cal` struct, which only the struct profile has.
    let is_stateful = has_cal || model.blocks.iter().any(crate::library::is_stateful_block);
    FunctionProfile { is_stateful, has_cal }
}

// ── PURE function emission ────────────────────────────────────────────────────

/// Collect inport blocks sorted by block ID for deterministic parameter order.
fn sorted_inports(model: &Model) -> Vec<&Block> {
    let mut v: Vec<_> = model.blocks.iter().filter(|b| b.kind == BlockKind::Inport).collect();
    v.sort_by_key(|b| b.id.as_str());
    v
}

/// Collect outport blocks sorted by block ID.
fn sorted_outports(model: &Model) -> Vec<&Block> {
    let mut v: Vec<_> = model.blocks.iter().filter(|b| b.kind == BlockKind::Outport).collect();
    v.sort_by_key(|b| b.id.as_str());
    v
}

/// Collect UnitDelay blocks sorted by block ID.
fn sorted_delays(model: &Model) -> Vec<&Block> {
    let mut v: Vec<_> = model.blocks.iter().filter(|b| b.kind == BlockKind::UnitDelay).collect();
    v.sort_by_key(|b| b.id.as_str());
    v
}

/// Whether any block keeps state between ticks (UnitDelay or stateful library).
fn has_block_state(model: &Model) -> bool {
    model.blocks.iter().any(crate::library::is_stateful_block)
}

/// Collect Parameter blocks sorted by block ID.
fn sorted_params(model: &Model) -> Vec<&Block> {
    let mut v: Vec<_> = model.blocks.iter().filter(|b| b.kind == BlockKind::Parameter).collect();
    v.sort_by_key(|b| b.id.as_str());
    v
}

fn emit_pure_header(model: &Model, fname: &str, engine_version: &str) -> String {
    let guard = format!("{}_H", fname.to_uppercase());
    let types = used_types(model);
    let uses_bool = types.contains(&ScalarType::Bool);

    let inports = sorted_inports(model);
    let outports = sorted_outports(model);
    // For pure functions: return type from outport's input port signal type
    let ret_type = {
        let op = &outports[0];
        let in_p = op.ports.iter().find(|p| p.direction == PortDirection::In).unwrap();
        &in_p.signal_type
    };

    let params: Vec<String> = inports
        .iter()
        .map(|b| {
            let op = b.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
            format!("{} {}", c_type_name(&op.signal_type), c_ident(&b.name))
        })
        .collect();
    let param_str = params.join(", ");

    let mut s = String::new();
    s.push_str(&format!("/* aaron_gen: {fname} — Aaron v{engine_version} */\n"));
    s.push_str(&format!("#ifndef {guard}\n#define {guard}\n\n"));
    s.push_str("#include <stdint.h>\n");
    if uses_bool {
        s.push_str("#include <stdbool.h>\n");
    }
    s.push_str(&format!("\n/* aaron:{model_id} */\n", model_id = model.id));
    s.push_str(&format!(
        "{ret} {fname}({params});\n",
        ret = c_type_name(ret_type),
        params = param_str
    ));
    s.push_str(&format!("\n#endif /* {guard} */\n"));
    s
}

fn emit_pure_source(
    model: &Model,
    fname: &str,
    engine_version: &str,
    eval_order: &[StableId],
) -> Result<String, P1GeneratorError> {
    let types = used_types(model);
    let uses_bool = types.contains(&ScalarType::Bool);
    let guard_name = format!("{fname}.h");

    let inports = sorted_inports(model);
    let outports = sorted_outports(model);
    let ret_type = {
        let op = &outports[0];
        let in_p = op.ports.iter().find(|p| p.direction == PortDirection::In).unwrap();
        in_p.signal_type.clone()
    };

    // Build driver map
    let mut driver: HashMap<&StableId, &StableId> = HashMap::new();
    for conn in &model.connections {
        driver.insert(&conn.to_port, &conn.from_port);
    }

    // Seed port_var with inport output ports → function parameter names
    let mut port_var: HashMap<StableId, String> = HashMap::new();
    for inb in &inports {
        let op = inb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
        port_var.insert(op.id.clone(), c_ident(&inb.name));
    }

    // Build block map
    let block_map: HashMap<&StableId, &Block> = model.blocks.iter().map(|b| (&b.id, b)).collect();

    // Collect param string
    let params: Vec<String> = inports
        .iter()
        .map(|b| {
            let op = b.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
            format!("{} {}", c_type_name(&op.signal_type), c_ident(&b.name))
        })
        .collect();
    let param_str = params.join(", ");

    let mut s = String::new();
    s.push_str(&format!("/* aaron_gen: {fname} — Aaron v{engine_version} */\n"));
    s.push_str(&format!("/* aaron:{model_id} */\n", model_id = model.id));
    s.push_str(&format!("#include \"{guard_name}\"\n\n"));
    s.push_str("#include <stdint.h>\n");
    if uses_bool { s.push_str("#include <stdbool.h>\n"); }
    s.push_str("#include <limits.h>\n\n");
    s.push_str(&emit_static_asserts(&types));
    s.push('\n');

    s.push_str(&format!(
        "{ret} {fname}({params})\n{{\n",
        ret = c_type_name(&ret_type),
        params = param_str
    ));

    for block_id in eval_order {
        let block = block_map[block_id];
        emit_one_block(block, false, false, &mut port_var, &driver, &mut s)?;
    }

    s.push_str("}\n");
    Ok(s)
}

// ── STATEFUL function emission ────────────────────────────────────────────────

fn emit_stateful_header(
    model: &Model,
    fname: &str,
    engine_version: &str,
    profile: &FunctionProfile,
) -> String {
    let guard = format!("{}_H", fname.to_uppercase());

    let delays  = sorted_delays(model);
    let inports = sorted_inports(model);
    let params  = sorted_params(model);
    let outports = sorted_outports(model);

    let mut s = String::new();
    s.push_str(&format!("/* aaron_gen: {fname} — Aaron v{engine_version} */\n"));
    s.push_str(&format!("#ifndef {guard}\n#define {guard}\n\n"));
    s.push_str("#include <stdint.h>\n");
    s.push_str("#include <stdbool.h>\n");
    s.push_str(&format!("\n/* aaron:{model_id} */\n\n", model_id = model.id));

    // State struct
    s.push_str("/*\n");
    s.push_str(&format!(" * {fname}_State — block state (caller-owned).\n"));
    s.push_str(&format!(" * Initialize with {fname}_Init before the first Step call.\n"));
    s.push_str(" */\n");
    s.push_str(&format!("typedef struct {{\n"));
    for delay_blk in &delays {
        let op = delay_blk.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
        let field = c_ident(&delay_blk.name);
        let cty = c_type_name(&op.signal_type);
        s.push_str(&format!("    {cty} {field}; /* aaron:{bid} */\n", bid = delay_blk.id));
    }
    for (blk, op) in sorted_lib_states(model) {
        for (i, v) in op.init_state().iter().enumerate() {
            s.push_str(&format!(
                "    {} {}_s{i}; /* aaron:{} */\n",
                v.signal_type().c_name(), c_ident(&blk.name), blk.id
            ));
        }
    }
    if !has_block_state(model) {
        s.push_str("    uint8_t reserved_; /* no block state; C11 forbids empty structs */\n");
    }
    s.push_str(&format!("}} {fname}_State;\n\n"));

    // In struct
    s.push_str(&format!("/* {fname}_In — per-tick inputs (caller-supplied, const). */\n"));
    s.push_str(&format!("typedef struct {{\n"));
    for inb in &inports {
        let op = inb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
        let field = c_ident(&inb.name);
        let cty = c_type_name(&op.signal_type);
        s.push_str(&format!("    {cty} {field}; /* aaron:{bid} */\n", bid = inb.id));
    }
    s.push_str(&format!("}} {fname}_In;\n\n"));

    // Cal struct (if has tunable parameters)
    if profile.has_cal {
        s.push_str(&format!(
            "/*\n * {fname}_Cal — calibration parameters (caller-supplied, const).\n"
        ));
        s.push_str(&format!(
            " * Must satisfy the declared constraints throughout the call.\n */\n"
        ));
        s.push_str(&format!("typedef struct {{\n"));
        for pb in &params {
            let op = pb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
            let field = c_ident(&pb.name);
            let cty = c_type_name(&op.signal_type);
            s.push_str(&format!("    {cty} {field}; /* aaron:{bid} */\n", bid = pb.id));
        }
        s.push_str(&format!("}} {fname}_Cal;\n\n"));
    }

    // Out struct
    s.push_str(&format!("/* {fname}_Out — per-tick outputs (caller-owned). */\n"));
    s.push_str(&format!("typedef struct {{\n"));
    for opb in &outports {
        let ip = opb.ports.iter().find(|p| p.direction == PortDirection::In).unwrap();
        let field = c_ident(&opb.name);
        let cty = c_type_name(&ip.signal_type);
        s.push_str(&format!("    {cty} {field}; /* aaron:{bid} */\n", bid = opb.id));
    }
    s.push_str(&format!("}} {fname}_Out;\n\n"));

    // Precondition note
    s.push_str(&format!(
        "/*\n * Preconditions:\n * - All pointers must be non-null, correctly aligned, and live\n"
    ));
    s.push_str(&format!(
        " *   for the duration of the call.\n"
    ));
    s.push_str(&format!(
        " * - in, cal and out must point to non-overlapping objects.\n"
    ));
    s.push_str(&format!(
        " * - Calibration data must meet any declared constraints during the call.\n"
    ));
    s.push_str(&format!(
        " * No heap, I/O, global state or OS dependencies in the algorithm.\n */\n\n"
    ));

    // Function declarations
    s.push_str(&format!("void {fname}_Init({fname}_State *state);\n"));
    if profile.has_cal {
        s.push_str(&format!(
            "void {fname}_Step({fname}_State *state, const {fname}_In *in,\n"
        ));
        s.push_str(&format!(
            "                 const {fname}_Cal *cal, {fname}_Out *out);\n"
        ));
    } else {
        s.push_str(&format!(
            "void {fname}_Step({fname}_State *state, const {fname}_In *in,\n"
        ));
        s.push_str(&format!("                 {fname}_Out *out);\n"));
    }

    s.push_str(&format!("\n#endif /* {guard} */\n"));
    s
}

fn emit_stateful_source(
    model: &Model,
    fname: &str,
    engine_version: &str,
    eval_order: &[StableId],
    profile: &FunctionProfile,
) -> Result<String, P1GeneratorError> {
    let types = used_types(model);
    let guard_name = format!("{fname}.h");

    let delays  = sorted_delays(model);
    let inports = sorted_inports(model);
    let params  = sorted_params(model);

    // Build driver map
    let mut driver_map: HashMap<&StableId, &StableId> = HashMap::new();
    for conn in &model.connections {
        driver_map.insert(&conn.to_port, &conn.from_port);
    }

    let block_map: HashMap<&StableId, &Block> = model.blocks.iter().map(|b| (&b.id, b)).collect();

    let mut s = String::new();
    s.push_str(&format!("/* aaron_gen: {fname} — Aaron v{engine_version} */\n"));
    s.push_str(&format!("/* aaron:{model_id} */\n", model_id = model.id));
    s.push_str(&format!("#include \"{guard_name}\"\n\n"));
    s.push_str("#include <stdint.h>\n");
    s.push_str("#include <stdbool.h>\n");
    s.push_str("#include <limits.h>\n\n");
    s.push_str(&emit_static_asserts(&types));
    s.push('\n');

    // ── _Init ──
    s.push_str(&format!("void {fname}_Init({fname}_State *state)\n{{\n"));
    for delay_blk in &delays {
        let op = delay_blk.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
        let init_json = delay_blk.parameters.get("initial_value")
            .unwrap_or(&serde_json::Value::Null);
        let init_lit = param_literal(&delay_blk.id, "initial_value", init_json, &op.signal_type)?;
        let field = c_ident(&delay_blk.name);
        s.push_str(&format!(
            "    state->{field} = {init_lit}; /* aaron:{bid} */\n",
            bid = delay_blk.id
        ));
    }
    for (blk, op) in sorted_lib_states(model) {
        for (slot, v) in lib_state_slots(blk, &op).iter().zip(op.init_state()) {
            s.push_str(&format!("    {slot} = {}; /* aaron:{} */\n", c_literal(&v), blk.id));
        }
    }
    if !has_block_state(model) {
        s.push_str("    state->reserved_ = 0u;\n");
    }
    s.push_str("}\n\n");

    // ── _Step ──
    if profile.has_cal {
        s.push_str(&format!(
            "void {fname}_Step({fname}_State *state, const {fname}_In *in,\n"
        ));
        s.push_str(&format!(
            "                 const {fname}_Cal *cal, {fname}_Out *out)\n{{\n"
        ));
    } else {
        s.push_str(&format!(
            "void {fname}_Step({fname}_State *state, const {fname}_In *in,\n"
        ));
        s.push_str(&format!("                 {fname}_Out *out)\n{{\n"));
    }

    // Seed port_var
    let mut port_var: HashMap<StableId, String> = HashMap::new();
    for inb in &inports {
        let op = inb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
        port_var.insert(op.id.clone(), format!("in->{}", c_ident(&inb.name)));
    }
    for pb in &params {
        let op = pb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
        port_var.insert(op.id.clone(), format!("cal->{}", c_ident(&pb.name)));
    }

    if !has_block_state(model) {
        s.push_str("    (void)state;\n");
    }

    // Phase 1: read Unit Delay state into locals
    if !delays.is_empty() {
        s.push_str("    /* Phase 1: read Unit Delay state */\n");
        for delay_blk in &delays {
            let op = delay_blk.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
            let cty = c_type_name(&op.signal_type);
            let field = c_ident(&delay_blk.name);
            let var_name = format!("{field}_out");
            s.push_str(&format!(
                "    {cty} {var_name} = state->{field}; /* aaron:{bid} */\n",
                bid = delay_blk.id
            ));
            port_var.insert(op.id.clone(), var_name);
        }
        s.push('\n');
    }

    // Phase 2: evaluate blocks in DFT topo order
    s.push_str("    /* Phase 2: combinational evaluation */\n");
    for block_id in eval_order {
        let block = block_map[block_id];
        // Outport writes to out->field in stateful case
        let is_outport_struct = block.kind == BlockKind::Outport;
        emit_one_block(block, true, is_outport_struct, &mut port_var, &driver_map, &mut s)?;
    }

    // Phase 3: commit Unit Delay state
    if !delays.is_empty() {
        s.push_str("\n    /* Phase 3: commit Unit Delay state */\n");
        for delay_blk in &delays {
            let in_port = delay_blk
                .ports
                .iter()
                .find(|p| p.direction == PortDirection::In)
                .ok_or_else(|| P1GeneratorError::UnconnectedInput {
                    block_id: delay_blk.id.clone(),
                    port_name: "in".to_string(),
                })?;
            let field = c_ident(&delay_blk.name);
            let new_val = resolve_var(&in_port.id, &delay_blk.id, "in", &driver_map, &port_var)?;
            s.push_str(&format!(
                "    state->{field} = {new_val}; /* aaron:{bid} */\n",
                bid = delay_blk.id
            ));
        }
    }
    let lib_states = sorted_lib_states(model);
    if !lib_states.is_empty() {
        s.push_str("\n    /* Phase 3: commit library block state (slot order) */\n");
        for (blk, op) in lib_states {
            let cname = c_ident(&blk.name);
            let ty = single_output(blk).unwrap().signal_type;
            let u = lib_inputs(blk, &driver_map, &port_var)?;
            let slots = lib_state_slots(blk, &op);
            let next = op.emit_next(ty, &u, &slots, &format!("{cname}_out"), &format!("{cname}_tmp"));
            for (slot, rhs) in slots.iter().zip(next) {
                s.push_str(&format!("    {slot} = {rhs}; /* aaron:{} */\n", blk.id));
            }
        }
    }

    s.push_str("}\n");
    Ok(s)
}

// ── Harness skeleton ─────────────────────────────────────────────────────────

fn emit_harness_skeleton(
    model: &Model,
    fname: &str,
    profile: &FunctionProfile,
) -> String {
    let inports  = sorted_inports(model);
    let outports = sorted_outports(model);
    let delays   = sorted_delays(model);
    let params   = sorted_params(model);

    let mut s = String::new();
    s.push_str(&format!("/* Aaron typed harness skeleton for {fname} */\n"));
    s.push_str(&format!("/* ARN-CGEN-001: atomic bundle includes source, header and harness */\n\n"));
    s.push_str(&format!("#include \"{fname}.h\"\n"));
    s.push_str("#include <stdint.h>\n");
    s.push_str("#include <stdbool.h>\n");
    s.push_str("#include <stdio.h>\n\n");

    if !profile.is_stateful {
        // Pure function skeleton
        let op  = &outports[0];
        let rop = op.ports.iter().find(|p| p.direction == PortDirection::In).unwrap();
        let ret_cty = c_type_name(&rop.signal_type);
        let first_in = inports.first().map(|b| {
            let op = b.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
            (c_type_name(&op.signal_type), c_ident(&b.name))
        });

        s.push_str("/* Example: pure scalar function. No state initialization needed. */\n");
        s.push_str("int main(void)\n{\n");
        if let Some((cty, pname)) = first_in {
            s.push_str(&format!("    {cty} {pname} = 0; /* replace with your input */\n"));
            s.push_str(&format!("    {ret_cty} result = {fname}({pname});\n"));
        } else {
            s.push_str(&format!("    {ret_cty} result = {fname}();\n"));
        }
        s.push_str("    printf(\"result = %lld\\n\", (long long)result);\n");
        s.push_str("    return 0;\n}\n");
    } else {
        // Stateful function skeleton
        s.push_str("/* Example: stateful function with caller-owned structs. */\n");
        s.push_str("/* Preconditions: all pointers non-null, non-overlapping. */\n");
        s.push_str("int main(void)\n{\n");
        s.push_str(&format!("    {fname}_State state;\n"));
        if profile.has_cal {
            s.push_str(&format!("    {fname}_Cal cal;\n"));
        }
        s.push_str(&format!("    {fname}_In  in;\n"));
        s.push_str(&format!("    {fname}_Out out;\n\n"));

        if profile.has_cal {
            for pb in &params {
                let op = pb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
                let field = c_ident(&pb.name);
                let zero = c_literal(&SignalValue::default_for(&op.signal_type));
                s.push_str(&format!("    cal.{field} = {zero}; /* replace with real calibration */\n"));
            }
            s.push('\n');
        }

        s.push_str(&format!("    {fname}_Init(&state);\n\n"));

        for inb in &inports {
            let op = inb.ports.iter().find(|p| p.direction == PortDirection::Out).unwrap();
            let field = c_ident(&inb.name);
            let zero = c_literal(&SignalValue::default_for(&op.signal_type));
            s.push_str(&format!("    in.{field} = {zero}; /* replace with your input */\n"));
        }
        s.push('\n');

        if profile.has_cal {
            s.push_str(&format!("    {fname}_Step(&state, &in, &cal, &out);\n"));
        } else {
            s.push_str(&format!("    {fname}_Step(&state, &in, &out);\n"));
        }

        for opb in &outports {
            let field = c_ident(&opb.name);
            s.push_str(&format!(
                "    printf(\"{fname}.{field} = %lld\\n\", (long long)out.{field});\n"
            ));
        }

        // Delay field display (optional for verification)
        for db in &delays {
            let field = c_ident(&db.name);
            s.push_str(&format!(
                "    printf(\"state.{field} = %d\\n\", (int)state.{field});\n"
            ));
        }

        s.push_str("    return 0;\n}\n");
    }
    s
}

// ── Public API ───────────────────────────────────────────────────────────────

/// Generate the complete P1 C bundle for a model.
///
/// Supports all P1 block kinds: Constant, Parameter, Saturation, Cast,
/// BoolAnd/Or/Not, Compare, Switch, BitwiseAnd, UnitDelay and Probe.
///
/// Pure functions (no UnitDelay) → scalar-return C11 function.
/// Stateful functions (with UnitDelay) → `_Init` + `_Step` with caller-owned structs.
///
/// Returns `Err` if the model contains an unsupported construct or has a cycle.
/// On failure the caller is responsible for preserving the prior bundle (ARN-CGEN-001.06).
pub fn generate_p1_bundle(
    model: &Model,
    engine_version: &str,
) -> Result<GeneratedP1Bundle, P1GeneratorError> {
    // Validate the function name as a C identifier
    validate_c_symbol(&model.name).map_err(|reason| P1GeneratorError::InvalidSymbol {
        name: model.name.clone(),
        reason,
    })?;
    check_source_map_ids(model).map_err(|reason| P1GeneratorError::InvalidSymbol {
        name: model.name.clone(),
        reason,
    })?;
    if let Err(diags) = crate::validate::validate_model(model) {
        let msgs: Vec<String> = diags.iter().map(|d| format!("{}: {}", d.code, d.message)).collect();
        return Err(P1GeneratorError::InvalidModel(msgs.join("; ")));
    }
    let model = &with_unique_c_names(model);

    let profile = detect_profile(model);
    let eval_order = topo_sort_dft_aware(model)?;

    let (header, source) = if profile.is_stateful {
        let hdr = emit_stateful_header(model, &model.name, engine_version, &profile);
        let src = emit_stateful_source(model, &model.name, engine_version, &eval_order, &profile)?;
        (hdr, src)
    } else {
        let hdr = emit_pure_header(model, &model.name, engine_version);
        let src = emit_pure_source(model, &model.name, engine_version, &eval_order)?;
        (hdr, src)
    };

    let harness = emit_harness_skeleton(model, &model.name, &profile);

    let source_digest  = sha256_of(&source);
    let header_digest  = sha256_of(&header);
    let harness_digest = sha256_of(&harness);

    // Build_Fingerprint manifest (compiler fields populated at build time)
    let manifest = BuildFingerprint {
        schema_version: "aaron/1.0.0".to_string(),
        source_digest:  Some(source_digest.clone()),
        harness_digest: Some(harness_digest.clone()),
        adapter_digest: None,
        compiler_identity: None, // populated at compile time
        linker_identity:   None,
        sysroot_digest:    None,
        runtime_digest:    None,
        target_triple:     Some("generic-c11".to_string()),
        flags: vec![
            "-std=c11".to_string(),
            "-Wall".to_string(),
            "-Wextra".to_string(),
            "-Wpedantic".to_string(),
        ],
    };
    let manifest_json = serde_json::to_string(&manifest)
        .unwrap_or_else(|_| "{}".to_string());
    let build_fingerprint_digest = sha256_of(&manifest_json);

    Ok(GeneratedP1Bundle {
        source,
        header,
        harness_skeleton: harness,
        function_name: model.name.clone(),
        source_digest,
        header_digest,
        harness_digest,
        build_fingerprint_manifest: manifest,
        build_fingerprint_digest,
        is_stateful: profile.is_stateful,
    })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interpreter::model_builders::{
        fan_latch_model, flag_at_bit7_model, limit_fan_demand_model,
    };
    use crate::ENGINE_VERSION;

    // ── Untrusted project text must not inject C ──────────────────────────────

    #[test]
    fn c_ident_never_emits_non_identifier_chars() {
        assert_eq!(c_ident("my-name"), "my_name");
        assert_eq!(c_ident("Unit Delay"), "Unit_Delay");
        assert_eq!(c_ident("x); system(\"rm\"); //"), "x___system__rm______");
        assert_eq!(c_ident("3bad"), "_3bad");
    }

    #[test]
    fn comment_breaking_block_id_is_rejected() {
        let mut m = fan_latch_model();
        m.blocks[0].id = "b*/ int evil; /*".to_string();
        assert!(generate_p1_bundle(&m, ENGINE_VERSION).is_err());
    }

    #[test]
    fn compare_op_outside_allowlist_is_rejected() {
        let mut m = fan_latch_model();
        let cmp = m.blocks.iter_mut().find(|b| b.kind == BlockKind::Compare).expect("FanLatch has a Compare");
        cmp.parameters = serde_json::json!({ "op": "; system(\"id\"); 0 ==" });
        assert!(generate_p1_bundle(&m, ENGINE_VERSION).is_err());
    }

    // ── F12: prototype matching ───────────────────────────────────────────────

    #[test]
    fn codegen_p1_limit_fan_demand_prototype() {
        let model = limit_fan_demand_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).expect("LFD generation must succeed");

        assert!(!bundle.is_stateful, "LimitFanDemand is a pure function");

        // Exact prototype from design section 6
        assert!(
            bundle.header.contains("uint8_t LimitFanDemand(int16_t request_pct);"),
            "header must contain exact prototype\n--- header ---\n{}",
            bundle.header
        );
        assert!(
            bundle.source.contains("uint8_t LimitFanDemand(int16_t request_pct)"),
            "source must contain function definition\n--- source ---\n{}",
            bundle.source
        );
    }

    #[test]
    fn codegen_p1_flag_at_bit7_prototype() {
        let model = flag_at_bit7_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).expect("FAB7 generation must succeed");

        assert!(!bundle.is_stateful, "FlagAtBit7 is a pure function");

        // Exact prototype from design section 6
        assert!(
            bundle.header.contains("bool FlagAtBit7(uint8_t value);"),
            "header must contain exact prototype\n--- header ---\n{}",
            bundle.header
        );
        assert!(
            bundle.source.contains("bool FlagAtBit7(uint8_t value)"),
            "source must contain function definition\n--- source ---\n{}",
            bundle.source
        );
    }

    #[test]
    fn codegen_p1_fan_latch_struct_interfaces() {
        let model = fan_latch_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).expect("FanLatch generation must succeed");

        assert!(bundle.is_stateful, "FanLatch is a stateful function");

        let hdr = &bundle.header;
        // State struct
        assert!(hdr.contains("FanLatch_State"), "header must have State struct");
        // In struct
        assert!(hdr.contains("FanLatch_In"), "header must have In struct");
        // Cal struct (FanLatch has calibration parameters)
        assert!(hdr.contains("FanLatch_Cal"), "header must have Cal struct");
        // Out struct
        assert!(hdr.contains("FanLatch_Out"), "header must have Out struct");
        // _Init declaration
        assert!(
            hdr.contains("void FanLatch_Init(FanLatch_State *state);"),
            "header must declare _Init\n--- header ---\n{}",
            hdr
        );
        // _Step declaration (matches design section 6 signature)
        assert!(
            hdr.contains("void FanLatch_Step(FanLatch_State *state, const FanLatch_In *in,"),
            "header must declare _Step\n--- header ---\n{}",
            hdr
        );
        assert!(
            hdr.contains("const FanLatch_Cal *cal, FanLatch_Out *out);"),
            "header must have Cal in _Step signature\n--- header ---\n{}",
            hdr
        );
    }

    #[test]
    fn codegen_p1_fan_latch_source_has_init_and_step() {
        let model = fan_latch_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        let src = &bundle.source;
        assert!(src.contains("void FanLatch_Init(FanLatch_State *state)"), "source must have _Init");
        assert!(src.contains("void FanLatch_Step("), "source must have _Step");
        // Phase comments
        assert!(src.contains("Phase 1: read Unit Delay state"), "source must have phase 1 comment");
        assert!(src.contains("Phase 2: combinational evaluation"), "source must have phase 2 comment");
        assert!(src.contains("Phase 3: commit Unit Delay state"), "source must have phase 3 comment");
    }

    #[test]
    fn codegen_p1_fan_latch_state_fields_in_structs() {
        let model = fan_latch_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        // Check In struct fields (sorted by block ID: blk-temp < blk-valid)
        assert!(bundle.header.contains("int16_t temp_raw;"), "In must have temp_raw");
        assert!(bundle.header.contains("bool valid;"), "In must have valid");
        // Check Cal struct fields
        assert!(bundle.header.contains("int16_t cut_in;"), "Cal must have cut_in");
        assert!(bundle.header.contains("int16_t cut_out;"), "Cal must have cut_out");
        // Check Out struct field
        assert!(bundle.header.contains("uint8_t duty_pct;"), "Out must have duty_pct");
    }

    #[test]
    fn codegen_p1_fan_latch_init_sets_initial_value() {
        let model = fan_latch_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        // The UnitDelay has initial_value=false; _Init must set state field to false
        let init_start = bundle.source.find("void FanLatch_Init").expect("_Init must exist");
        let init_end = bundle.source.find("void FanLatch_Step").expect("_Step must exist");
        let init_body = &bundle.source[init_start..init_end];
        assert!(
            init_body.contains("= false;"),
            "_Init must set state to false\n--- init body ---\n{}",
            init_body
        );
    }

    #[test]
    fn codegen_p1_source_contains_static_assert() {
        // All three P1 functions must contain _Static_assert guards (ARN-EMIT-002.02)
        for (name, model) in &[
            ("LimitFanDemand", limit_fan_demand_model()),
            ("FlagAtBit7",     flag_at_bit7_model()),
            ("FanLatch",       fan_latch_model()),
        ] {
            let bundle = generate_p1_bundle(model, ENGINE_VERSION).unwrap();
            assert!(
                bundle.source.contains("_Static_assert"),
                "{name}: source must contain _Static_assert guards"
            );
        }
    }

    #[test]
    fn codegen_p1_source_contains_source_map_comments() {
        // Every source must annotate statements with /* aaron:<block_id> */
        for (name, model) in &[
            ("LimitFanDemand", limit_fan_demand_model()),
            ("FlagAtBit7",     flag_at_bit7_model()),
            ("FanLatch",       fan_latch_model()),
        ] {
            let bundle = generate_p1_bundle(model, ENGINE_VERSION).unwrap();
            assert!(
                bundle.source.contains("/* aaron:"),
                "{name}: source must contain source-map comments"
            );
        }
    }

    // ── F06: determinism and layout independence ──────────────────────────────

    #[test]
    fn codegen_p1_deterministic() {
        // Same model → byte-identical source (ARN-CGEN-001.07)
        for (name, model) in &[
            ("LimitFanDemand", limit_fan_demand_model()),
            ("FlagAtBit7",     flag_at_bit7_model()),
            ("FanLatch",       fan_latch_model()),
        ] {
            let b1 = generate_p1_bundle(model, ENGINE_VERSION).unwrap();
            let b2 = generate_p1_bundle(model, ENGINE_VERSION).unwrap();
            assert_eq!(b1.source, b2.source, "{name}: source must be deterministic");
            assert_eq!(b1.header, b2.header, "{name}: header must be deterministic");
            assert_eq!(b1.source_digest, b2.source_digest, "{name}: digest must be stable");
        }
    }

    #[test]
    fn codegen_p1_layout_independent() {
        // The Model struct carries no layout data; two generations with the same
        // semantic model must produce byte-identical source regardless of any
        // layout change (ARN-EDIT-001.09).  This test shows that explicitly.
        let model = limit_fan_demand_model();
        // "Layout change": in production this would change block positions in
        // the layout JSON.  Since Model contains no layout fields, two calls
        // with the same model are structurally identical.
        let b1 = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
        let b2 = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
        assert_eq!(
            b1.source, b2.source,
            "layout change must not affect generated source"
        );
        assert_eq!(
            b1.build_fingerprint_digest, b2.build_fingerprint_digest,
            "Build_Fingerprint must be identical for layout-only change"
        );
    }

    #[test]
    fn codegen_p1_serialization_order_independent() {
        // A model with blocks in a different list order but same stable IDs
        // must produce byte-identical source (ARN-GRAPH-002.05).
        let mut model = limit_fan_demand_model();
        let b1 = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        // Reverse block order (different serialization order, same IDs)
        model.blocks.reverse();
        let b2 = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        assert_eq!(
            b1.source, b2.source,
            "block serialization order must not affect generated source"
        );
    }

    // ── Build_Fingerprint ─────────────────────────────────────────────────────

    #[test]
    fn codegen_p1_build_fingerprint_contains_source_digest() {
        let model = fan_latch_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        // The manifest must carry the source digest
        let mf = &bundle.build_fingerprint_manifest;
        assert!(mf.source_digest.is_some(), "build fingerprint must include source digest");
        assert_eq!(
            mf.source_digest.as_ref().unwrap(),
            &bundle.source_digest,
            "manifest source digest must match actual source digest"
        );
        // Overall fingerprint must be a valid sha256 hex
        assert_eq!(bundle.build_fingerprint_digest.algorithm, "sha256");
        assert_eq!(bundle.build_fingerprint_digest.hex.len(), 64);
    }

    #[test]
    fn codegen_p1_changed_source_changes_fingerprint() {
        // Different engine versions → different source → different fingerprint
        let model = limit_fan_demand_model();
        let b1 = generate_p1_bundle(&model, "0.1.0-t07").unwrap();
        let b2 = generate_p1_bundle(&model, "0.1.0-t07-alt").unwrap();
        assert_ne!(
            b1.source_digest, b2.source_digest,
            "different engine version must produce different source digest"
        );
        assert_ne!(
            b1.build_fingerprint_digest, b2.build_fingerprint_digest,
            "different source must produce different build fingerprint"
        );
    }

    // ── Symbol validation ─────────────────────────────────────────────────────

    #[test]
    fn codegen_p1_valid_symbols_pass() {
        for name in &["LimitFanDemand", "FlagAtBit7", "FanLatch", "my_func", "_helper"] {
            validate_c_symbol(name).unwrap_or_else(|e| panic!("valid symbol '{name}' rejected: {e}"));
        }
    }

    #[test]
    fn codegen_p1_reserved_keyword_rejected() {
        for name in &["int", "void", "struct", "bool", "true", "false", "NULL", "INT16_MIN"] {
            assert!(
                validate_c_symbol(name).is_err(),
                "reserved keyword/name '{name}' must be rejected"
            );
        }
    }

    #[test]
    fn codegen_p1_invalid_identifier_rejected() {
        // Starts with digit
        assert!(validate_c_symbol("123abc").is_err(), "must reject '123abc'");
        // Contains hyphen
        assert!(validate_c_symbol("my-func").is_err(), "must reject 'my-func'");
        // Empty
        assert!(validate_c_symbol("").is_err(), "must reject empty string");
        // Contains space
        assert!(validate_c_symbol("my func").is_err(), "must reject name with space");
    }

    #[test]
    fn codegen_p1_model_with_reserved_name_rejected() {
        // A model whose name is a reserved keyword must fail generation
        let mut model = limit_fan_demand_model();
        model.name = "int".to_string(); // reserved
        let result = generate_p1_bundle(&model, ENGINE_VERSION);
        assert!(
            result.is_err(),
            "model with reserved C name must fail generation"
        );
    }

    // ── Prior bundle preservation on failure ──────────────────────────────────

    #[test]
    fn codegen_p1_failed_generation_does_not_modify_prior_bundle() {
        // A generation failure (cycle/unsupported/reserved name) must not
        // change the previously generated bundle.  Since generate_p1_bundle
        // returns Result, the caller never receives a partial bundle —
        // they retain their prior successful bundle.
        let model = limit_fan_demand_model();
        let good_bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();

        // Attempt a failing generation (reserved name)
        let mut bad_model = limit_fan_demand_model();
        bad_model.name = "void".to_string();
        let result = generate_p1_bundle(&bad_model, ENGINE_VERSION);
        assert!(result.is_err(), "must fail");

        // good_bundle is unaffected (it was returned by value; no mutation)
        let rebundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
        assert_eq!(
            good_bundle.source, rebundle.source,
            "prior bundle must remain byte-identical after a failed attempt"
        );
    }

    // ── Harness skeleton completeness ─────────────────────────────────────────

    #[test]
    fn codegen_p1_harness_skeleton_includes_header() {
        let model = fan_latch_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
        assert!(bundle.harness_skeleton.contains("#include \"FanLatch.h\""));
        assert!(bundle.harness_skeleton.contains("FanLatch_Init("));
        assert!(bundle.harness_skeleton.contains("FanLatch_Step("));
    }

    #[test]
    fn codegen_p1_harness_skeleton_pure_function() {
        let model = limit_fan_demand_model();
        let bundle = generate_p1_bundle(&model, ENGINE_VERSION).unwrap();
        assert!(bundle.harness_skeleton.contains("#include \"LimitFanDemand.h\""));
        assert!(bundle.harness_skeleton.contains("LimitFanDemand("));
    }
}

#[cfg(test)]
mod unique_name_tests {
    use super::*;
    use crate::interpreter::model_builders::{fan_latch_model, limit_fan_demand_model};

    #[test]
    fn unique_names_leave_existing_models_unchanged_and_are_idempotent() {
        for m in [fan_latch_model(), limit_fan_demand_model()] {
            let renamed = with_unique_c_names(&m);
            for (a, b) in m.blocks.iter().zip(&renamed.blocks) {
                assert_eq!(c_ident(&a.name), b.name);
            }
            assert_eq!(with_unique_c_names(&renamed), renamed);
        }
    }

    #[test]
    fn clashes_reserved_words_and_derived_locals_are_resolved() {
        let mut m = fan_latch_model();
        let names = ["Add", "Add", "int", "Add_out", "Add-2"];
        for (b, n) in m.blocks.iter_mut().zip(names) {
            b.name = n.to_string();
        }
        let r = with_unique_c_names(&m);
        let got: Vec<&str> = r.blocks.iter().map(|b| b.name.as_str()).collect();
        let mut seen = std::collections::HashSet::new();
        for n in &got {
            assert!(validate_c_symbol(n).is_ok(), "{n} must be a valid C symbol");
            for f in [n.to_string(), format!("{n}_out"), format!("{n}_tmp")] {
                assert!(seen.insert(f.clone()), "{f} emitted twice in {got:?}");
            }
        }
    }
}
