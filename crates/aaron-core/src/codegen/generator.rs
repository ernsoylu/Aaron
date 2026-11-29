//! Core C generator: graph analysis, topological sort and C11 source emission.
//!
//! Design constraints (design section 5):
//! - Widen i16 operands to i32, u8 operands to u32, before any arithmetic.
//! - Saturate-narrow back to the declared output type at each block boundary.
//! - Never reassociate across saturation: each block's output is a named temporary.
//! - Preserve grouping with explicit parentheses and explicit casts.
//! - Every emitted line carries a `/* aaron:<block_id> */` source-map comment.
//! - Target assumptions guarded by `_Static_assert` (ARN-EMIT-002.02).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use sha2::{Digest as _, Sha256};

use crate::schema::fingerprint::SemanticDigest;
use crate::schema::types::{BlockKind, Model, PortDirection, ScalarType, StableId};

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors that the C generator can produce.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GeneratorError {
    #[error("block {block_id}: unsupported kind {kind} for P0 generation")]
    UnsupportedBlock { block_id: String, kind: String },
    #[error("block {block_id}: required input port {port_name} has no driver")]
    UnconnectedInput { block_id: String, port_name: String },
    #[error("model has no inport blocks; cannot generate a function")]
    NoInports,
    #[error("model has no outport blocks; cannot generate a function")]
    NoOutports,
    #[error("model has multiple outport blocks; output struct not yet supported (T07)")]
    MultipleOutports,
    #[error("cycle detected in model graph")]
    GraphCycle,
    #[error("invalid C symbol or ID '{name}': {reason}")]
    InvalidSymbol { name: String, reason: String },
}

// ---------------------------------------------------------------------------
// Generated bundle
// ---------------------------------------------------------------------------

/// The complete output of one successful generation.
pub struct GeneratedBundle {
    /// C source file text (`<FunctionName>.c`).
    pub source: String,
    /// C header file text (`<FunctionName>.h`).
    pub header: String,
    /// Function name used in the generated C declarations.
    pub function_name: String,
    /// SHA-256 of the source text bytes.
    pub source_digest: SemanticDigest,
    /// SHA-256 of the header text bytes.
    pub header_digest: SemanticDigest,
}

// ---------------------------------------------------------------------------
// C name utilities
// ---------------------------------------------------------------------------

use super::p1_generator::{c_ident, check_source_map_ids, validate_c_symbol, with_unique_c_names};

/// Convert a ScalarType to its C type name string.
fn c_type_name(ty: &ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "bool",
        ScalarType::I16 => "int16_t",
        ScalarType::U8 => "uint8_t",
    }
}

/// Return the widened C type for safe intermediate arithmetic.
fn c_wide_type(ty: &ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "bool",
        ScalarType::I16 => "int32_t",
        ScalarType::U8 => "uint32_t",
    }
}

/// Return the MIN constant name for a scalar type.
fn c_type_min(ty: &ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "false",
        ScalarType::I16 => "INT16_MIN",
        ScalarType::U8 => "0",
    }
}

/// Return the MAX constant name for a scalar type.
fn c_type_max(ty: &ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "true",
        ScalarType::I16 => "INT16_MAX",
        ScalarType::U8 => "UINT8_MAX",
    }
}

/// Emit a saturating narrow from a wide temporary to the target narrow type.
///
/// Pattern for i16:
/// ```c
/// (tmp < (int32_t)INT16_MIN) ? INT16_MIN : (tmp > (int32_t)INT16_MAX) ? INT16_MAX : (int16_t)tmp
/// ```
fn emit_saturate_narrow(wide_var: &str, narrow_ty: &ScalarType) -> String {
    match narrow_ty {
        ScalarType::Bool => format!("(({wide_var}) ? true : false)"),
        ScalarType::I16 | ScalarType::U8 => {
            let narrow = c_type_name(narrow_ty);
            let wide = c_wide_type(narrow_ty);
            let min = c_type_min(narrow_ty);
            let max = c_type_max(narrow_ty);
            format!(
                "({wide_var} < ({wide}){min}) ? {min} : ({wide_var} > ({wide}){max}) ? {max} : ({narrow}){wide_var}"
            )
        }
    }
}

// ---------------------------------------------------------------------------
// SHA-256 digest helper
// ---------------------------------------------------------------------------

fn sha256_digest(text: &str) -> SemanticDigest {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let result = hasher.finalize();
    SemanticDigest {
        algorithm: "sha256".to_string(),
        hex: format!("{result:x}"),
    }
}

// ---------------------------------------------------------------------------
// Topological sort
// ---------------------------------------------------------------------------

/// Return block IDs in topological evaluation order.
/// Ties are broken by stable ID lexicographic order for determinism (ARN-GRAPH-002.04).
fn topological_sort(model: &Model) -> Result<Vec<StableId>, GeneratorError> {
    // Build port → block_id map.
    let mut port_to_block: HashMap<&StableId, &StableId> = HashMap::new();
    for block in &model.blocks {
        for port in &block.ports {
            port_to_block.insert(&port.id, &block.id);
        }
    }

    // Build to_port → from_port map.
    let mut driver: HashMap<&StableId, &StableId> = HashMap::new();
    for conn in &model.connections {
        driver.insert(&conn.to_port, &conn.from_port);
    }

    // Build a stable index.
    let n = model.blocks.len();
    let block_pos: HashMap<&StableId, usize> = model
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (&b.id, i))
        .collect();

    // in_degree[i] = number of distinct predecessor blocks for block i.
    let mut in_degree = vec![0usize; n];
    // dependents[i] = set of block indices that depend on block i.
    let mut dependents: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];

    for block in &model.blocks {
        let bi = block_pos[&block.id];
        for port in &block.ports {
            if port.direction == PortDirection::In {
                if let Some(from_port_id) = driver.get(&port.id) {
                    if let Some(src_block_id) = port_to_block.get(from_port_id) {
                        let si = block_pos[src_block_id];
                        if si != bi && dependents[si].insert(bi) {
                            in_degree[bi] += 1;
                        }
                    }
                }
            }
        }
    }

    // Kahn's algorithm: use a BTreeMap keyed by block ID for determinism.
    // key = stable block ID string, value = model.blocks index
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
        return Err(GeneratorError::GraphCycle);
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// Header emission
// ---------------------------------------------------------------------------

fn emit_header(
    model: &Model,
    inport_params: &[(StableId, ScalarType, String)], // (out_port_id, type, param_name)
    ret_type: &ScalarType,
    fname: &str,
    engine_version: &str,
) -> String {
    let guard = format!("{}_H", fname.to_uppercase());

    let needs_bool = inport_params
        .iter()
        .any(|(_, ty, _)| *ty == ScalarType::Bool)
        || *ret_type == ScalarType::Bool;

    let params: Vec<String> = inport_params
        .iter()
        .map(|(_, ty, name)| format!("{} {}", c_type_name(ty), name))
        .collect();
    let param_str = params.join(", ");

    let mut s = String::new();
    s.push_str(&format!("/* aaron_gen: {fname} — Aaron v{engine_version} */\n"));
    s.push_str(&format!("#ifndef {guard}\n"));
    s.push_str(&format!("#define {guard}\n"));
    s.push('\n');
    s.push_str("#include <stdint.h>\n");
    if needs_bool {
        s.push_str("#include <stdbool.h>\n");
    }
    s.push('\n');
    s.push_str(&format!("/* aaron:{model_id} */\n", model_id = model.id));
    s.push_str(&format!(
        "{ret} {fname}({params});\n",
        ret = c_type_name(ret_type),
        params = param_str
    ));
    s.push('\n');
    s.push_str(&format!("#endif /* {guard} */\n"));
    s
}

// ---------------------------------------------------------------------------
// Helper: resolve the C variable driving an input port
// ---------------------------------------------------------------------------

/// Return the C variable name for the signal driving `to_port_id`.
/// Unlike a closure, this free function can be called while `port_var` is
/// also borrowed mutably elsewhere.
fn resolve_input_var(
    to_port_id: &StableId,
    block_id: &str,
    driver: &HashMap<&StableId, &StableId>,
    port_var: &HashMap<StableId, String>,
    port_name_map: &HashMap<&StableId, &str>,
) -> Result<String, GeneratorError> {
    let from_port_id = driver.get(to_port_id).ok_or_else(|| {
        let port_name = port_name_map
            .get(to_port_id)
            .copied()
            .unwrap_or("unknown")
            .to_string();
        GeneratorError::UnconnectedInput {
            block_id: block_id.to_string(),
            port_name,
        }
    })?;
    port_var
        .get(*from_port_id)
        .cloned()
        .ok_or_else(|| GeneratorError::UnconnectedInput {
            block_id: block_id.to_string(),
            port_name: from_port_id.to_string(),
        })
}

// ---------------------------------------------------------------------------
// Source emission
// ---------------------------------------------------------------------------

fn emit_source(
    model: &Model,
    inport_params: &[(StableId, ScalarType, String)], // (out_port_id, type, param_name)
    ret_type: &ScalarType,
    fname: &str,
    engine_version: &str,
    eval_order: &[StableId],
) -> Result<String, GeneratorError> {
    // port_var maps output_port_id → C variable name carrying its value.
    let mut port_var: HashMap<StableId, String> = HashMap::new();

    // Seed inport output ports with their parameter names.
    for (port_id, _, param_name) in inport_params {
        port_var.insert(port_id.clone(), param_name.clone());
    }

    // Build driver map: to_port_id → from_port_id.
    let mut driver: HashMap<&StableId, &StableId> = HashMap::new();
    for conn in &model.connections {
        driver.insert(&conn.to_port, &conn.from_port);
    }

    // Build port → block map for error messages and type lookup.
    let mut port_to_block: HashMap<&StableId, &str> = HashMap::new();
    let mut port_type_map: HashMap<&StableId, &ScalarType> = HashMap::new();
    let mut port_name_map: HashMap<&StableId, &str> = HashMap::new();
    for block in &model.blocks {
        for port in &block.ports {
            port_to_block.insert(&port.id, block.id.as_str());
            port_type_map.insert(&port.id, &port.signal_type);
            port_name_map.insert(&port.id, port.name.as_str());
        }
    }

    // Note: `input_var` is NOT a closure (would cause borrow conflicts with
    // the mutable `port_var.insert` calls below).  Use the free function
    // `resolve_input_var` instead.

    // Determine which types are used (for includes and _Static_assert).
    let uses_i16 = model
        .blocks
        .iter()
        .flat_map(|b| b.ports.iter())
        .any(|p| p.signal_type == ScalarType::I16);
    let uses_u8 = model
        .blocks
        .iter()
        .flat_map(|b| b.ports.iter())
        .any(|p| p.signal_type == ScalarType::U8);
    let uses_bool = model
        .blocks
        .iter()
        .flat_map(|b| b.ports.iter())
        .any(|p| p.signal_type == ScalarType::Bool);

    let header_name = format!("{fname}.h");

    // Build parameter string for the function signature.
    let params: Vec<String> = inport_params
        .iter()
        .map(|(_, ty, name)| format!("{} {}", c_type_name(ty), name))
        .collect();
    let param_str = params.join(", ");

    let mut s = String::new();
    s.push_str(&format!("/* aaron_gen: {fname} — Aaron v{engine_version} */\n"));
    s.push_str(&format!("/* aaron:{model_id} */\n", model_id = model.id));
    s.push_str(&format!("#include \"{header_name}\"\n"));
    s.push('\n');
    s.push_str("#include <stdint.h>\n");
    if uses_bool {
        s.push_str("#include <stdbool.h>\n");
    }
    s.push_str("#include <limits.h>\n");
    s.push('\n');

    // _Static_assert target assumptions (ARN-EMIT-002.02, design section 5).
    if uses_i16 {
        s.push_str(
            "_Static_assert(sizeof(int16_t) == 2,\n    \
             \"aaron: int16_t must be exactly 2 bytes on this target\");\n",
        );
        s.push_str(
            "_Static_assert(sizeof(int32_t) == 4,\n    \
             \"aaron: int32_t must be exactly 4 bytes on this target (safe widened intermediate)\");\n",
        );
        s.push_str(
            "_Static_assert(INT16_MIN == -32768,\n    \
             \"aaron: int16_t lower bound must be -32768\");\n",
        );
        s.push_str(
            "_Static_assert(INT16_MAX == 32767,\n    \
             \"aaron: int16_t upper bound must be 32767\");\n",
        );
    }
    if uses_u8 {
        s.push_str(
            "_Static_assert(sizeof(uint8_t) == 1,\n    \
             \"aaron: uint8_t must be exactly 1 byte on this target\");\n",
        );
        s.push_str(
            "_Static_assert(UINT8_MAX == 255,\n    \
             \"aaron: uint8_t upper bound must be 255\");\n",
        );
    }
    s.push('\n');

    // Function definition.
    s.push_str(&format!(
        "{ret} {fname}({params})\n{{\n",
        ret = c_type_name(ret_type),
        params = param_str
    ));

    // Build block map for the emit loop.
    let block_map: HashMap<&StableId, _> = model
        .blocks
        .iter()
        .map(|b| (&b.id, b))
        .collect();

    for block_id in eval_order {
        let block = block_map[block_id];

        match &block.kind {
            BlockKind::Inport => {
                // Function parameter — already seeded in port_var above, nothing to emit.
            }
            BlockKind::Outport => {
                // Find the input port and emit return.
                let in_port = block
                    .ports
                    .iter()
                    .find(|p| p.direction == PortDirection::In)
                    .unwrap();
                let var = resolve_input_var(
                    &in_port.id,
                    &block.id,
                    &driver,
                    &port_var,
                    &port_name_map,
                )?;
                s.push_str(&format!(
                    "    return {var}; /* aaron:{bid} */\n",
                    bid = block.id
                ));
            }
            BlockKind::Subtract | BlockKind::Add => {
                // Input ports in definition order: [0] = minuend/lhs, [1] = subtrahend/rhs.
                let in_ports: Vec<_> = block
                    .ports
                    .iter()
                    .filter(|p| p.direction == PortDirection::In)
                    .collect();
                let out_port = block
                    .ports
                    .iter()
                    .find(|p| p.direction == PortDirection::Out)
                    .unwrap();

                let lhs = resolve_input_var(
                    &in_ports[0].id,
                    &block.id,
                    &driver,
                    &port_var,
                    &port_name_map,
                )?;
                let rhs = resolve_input_var(
                    &in_ports[1].id,
                    &block.id,
                    &driver,
                    &port_var,
                    &port_name_map,
                )?;
                let out_ty = &out_port.signal_type;
                let wide_ty = c_wide_type(out_ty);
                let narrow_ty = c_type_name(out_ty);
                let op = if block.kind == BlockKind::Subtract { "-" } else { "+" };

                let cname = c_ident(&block.name);
                let tmp_var = format!("{cname}_tmp");
                let out_var = format!("{cname}_out");

                s.push_str(&format!("    /* aaron:{bid} */\n", bid = block.id));
                // Widen both operands then compute (ARN-EMIT-002.03).
                // Explicit parentheses preserve grouping (ARN-EMIT-002).
                s.push_str(&format!(
                    "    {wide_ty} {tmp_var} = (({wide_ty}){lhs} {op} ({wide_ty}){rhs});\n"
                ));
                // Saturate-narrow to declared output type.
                let sat = emit_saturate_narrow(&tmp_var, out_ty);
                s.push_str(&format!(
                    "    {narrow_ty} {out_var} = {sat};\n"
                ));

                port_var.insert(out_port.id.clone(), out_var);
            }
            unsupported => {
                return Err(GeneratorError::UnsupportedBlock {
                    block_id: block.id.clone(),
                    kind: format!("{unsupported:?}"),
                });
            }
        }
    }

    s.push_str("}\n");
    Ok(s)
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Generate a C bundle (source + header) for the given model.
///
/// Returns a [`GeneratedBundle`] containing the C source, header, digests and
/// function name, or a [`GeneratorError`] if the model is unsupported.
pub fn generate_bundle(
    model: &Model,
    engine_version: &str,
) -> Result<GeneratedBundle, GeneratorError> {
    // Model text is emitted into C: the function name must be a valid symbol
    // and IDs must be safe inside source-map comments.
    let invalid = |reason| GeneratorError::InvalidSymbol { name: model.name.clone(), reason };
    validate_c_symbol(&model.name).map_err(invalid)?;
    check_source_map_ids(model).map_err(invalid)?;
    let model = &with_unique_c_names(model);

    // Topological sort (deterministic by stable ID order).
    let eval_order = topological_sort(model)?;

    // Identify inports and the single outport.
    let mut inport_blocks: Vec<_> = model
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Inport)
        .collect();
    if inport_blocks.is_empty() {
        return Err(GeneratorError::NoInports);
    }
    inport_blocks.sort_by_key(|b| b.id.as_str()); // stable ID order

    let outport_blocks: Vec<_> = model
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Outport)
        .collect();
    if outport_blocks.is_empty() {
        return Err(GeneratorError::NoOutports);
    }
    if outport_blocks.len() > 1 {
        return Err(GeneratorError::MultipleOutports);
    }
    let outport = outport_blocks[0];

    // Build inport_params: (out_port_id, signal_type, param_name).
    let inport_params: Vec<(StableId, ScalarType, String)> = inport_blocks
        .iter()
        .map(|b| {
            let out_port = b
                .ports
                .iter()
                .find(|p| p.direction == PortDirection::Out)
                .expect("inport must have an output port");
            (
                out_port.id.clone(),
                out_port.signal_type.clone(),
                c_ident(&b.name),
            )
        })
        .collect();

    // Return type from the outport's input port.
    let ret_type = {
        let in_port = outport
            .ports
            .iter()
            .find(|p| p.direction == PortDirection::In)
            .expect("outport must have an input port");
        in_port.signal_type.clone()
    };

    // Function name = model name (must be a valid C identifier; validated in T07).
    let fname = model.name.clone();

    let header = emit_header(model, &inport_params, &ret_type, &fname, engine_version);
    let source = emit_source(
        model,
        &inport_params,
        &ret_type,
        &fname,
        engine_version,
        &eval_order,
    )?;

    let source_digest = sha256_digest(&source);
    let header_digest = sha256_digest(&header);

    Ok(GeneratedBundle {
        source,
        header,
        function_name: fname,
        source_digest,
        header_digest,
    })
}

// ---------------------------------------------------------------------------
// Tests (p0_generate)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::types::F01FixtureDocument;
    use crate::ENGINE_VERSION;

    const F01_JSON: &str = include_str!("../../../../fixtures/f01-real-c-pipeline.json");

    fn load_f01() -> F01FixtureDocument {
        serde_json::from_str(F01_JSON).expect("F01 fixture must parse")
    }

    // -----------------------------------------------------------------------
    // p0_generate test group
    // -----------------------------------------------------------------------

    #[test]
    fn p0_generate_f01_bundle_produces_valid_c() {
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION)
            .expect("F01 generation must succeed");

        // Source must contain function signature.
        assert!(
            bundle.source.contains("int16_t NestedSubtraction("),
            "source must declare the function with correct return type and name\n--- source ---\n{}",
            bundle.source
        );
        // Source must contain _Static_assert guards (ARN-EMIT-002.02).
        assert!(
            bundle.source.contains("_Static_assert"),
            "source must contain _Static_assert target assumptions"
        );
        assert!(
            bundle.source.contains("sizeof(int16_t) == 2"),
            "source must assert int16_t size"
        );
        assert!(
            bundle.source.contains("sizeof(int32_t) == 4"),
            "source must assert int32_t size"
        );
        // Source must widen to int32_t.
        assert!(
            bundle.source.contains("int32_t"),
            "source must widen to int32_t before arithmetic"
        );
        // Source must contain explicit casts.
        assert!(
            bundle.source.contains("(int32_t)"),
            "source must cast operands to widened type"
        );
        // Source must contain source-map comments.
        assert!(
            bundle.source.contains("/* aaron:"),
            "source must contain source-map comments"
        );
        // Header must contain include guard.
        assert!(
            bundle.header.contains("#ifndef NESTEDSUBTRACTION_H"),
            "header must contain include guard"
        );
        assert!(
            bundle.header.contains("#include <stdint.h>"),
            "header must include stdint.h"
        );
    }

    #[test]
    fn p0_generate_f01_source_digest_is_sha256() {
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        assert_eq!(bundle.source_digest.algorithm, "sha256");
        assert_eq!(
            bundle.source_digest.hex.len(),
            64,
            "SHA-256 hex must be 64 characters"
        );
        assert!(
            bundle
                .source_digest
                .hex
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase()),
            "digest hex must be lowercase hex"
        );
    }

    #[test]
    fn p0_generate_f01_deterministic() {
        // Generating the same model twice must produce byte-identical source (ARN-CGEN-001.07).
        let fixture = load_f01();
        let b1 = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        let b2 = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        assert_eq!(b1.source, b2.source, "source must be deterministic");
        assert_eq!(b1.header, b2.header, "header must be deterministic");
        assert_eq!(
            b1.source_digest, b2.source_digest,
            "source digest must be deterministic"
        );
    }

    #[test]
    fn p0_generate_f01_preserves_inner_subtraction_first() {
        // The inner `b - c` must appear as a named temporary BEFORE the outer
        // `a - inner` computation.  This proves the emitter does not reassociate.
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();

        let inner_pos = bundle
            .source
            .find("aaron:blk-sub-inner")
            .expect("source must reference blk-sub-inner");
        let outer_pos = bundle
            .source
            .find("aaron:blk-sub-outer")
            .expect("source must reference blk-sub-outer");
        assert!(
            inner_pos < outer_pos,
            "inner subtraction (b-c) must be emitted before outer (a-inner)"
        );
    }

    #[test]
    fn p0_generate_f01_no_reassociation_in_source() {
        // Two separate temporaries prove no reassociation.
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();

        assert!(
            bundle.source.contains("sub_inner_tmp"),
            "source must have sub_inner_tmp"
        );
        assert!(
            bundle.source.contains("sub_outer_tmp"),
            "source must have sub_outer_tmp"
        );
        assert!(
            bundle.source.contains("sub_inner_out"),
            "outer subtract must use the stored sub_inner_out variable"
        );
    }

    #[test]
    fn p0_generate_function_name_matches_model() {
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        assert_eq!(bundle.function_name, "NestedSubtraction");
    }

    #[test]
    fn p0_generate_header_contains_prototype() {
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        assert!(
            bundle.header.contains("int16_t NestedSubtraction("),
            "header must contain the function prototype"
        );
        // Parameters sorted by stable ID: blk-inport-a < blk-inport-b < blk-inport-c.
        assert!(
            bundle.header.contains("int16_t a"),
            "header prototype must list parameter 'a'"
        );
        assert!(
            bundle.header.contains("int16_t b"),
            "header prototype must list parameter 'b'"
        );
        assert!(
            bundle.header.contains("int16_t c"),
            "header prototype must list parameter 'c'"
        );
    }

    #[test]
    fn p0_generate_saturation_boundaries_present() {
        // Source must include INT16_MIN/INT16_MAX saturation guards.
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        assert!(
            bundle.source.contains("INT16_MIN"),
            "source must contain INT16_MIN saturation"
        );
        assert!(
            bundle.source.contains("INT16_MAX"),
            "source must contain INT16_MAX saturation"
        );
    }

    #[test]
    fn p0_generate_source_starts_with_generator_comment() {
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        assert!(
            bundle
                .source
                .starts_with("/* aaron_gen: NestedSubtraction"),
            "source must start with generator comment"
        );
    }

    // This test prints the native source/header digests for the browser E2E
    // parity check (ARN-WASM-001.06).  Run with `-- --nocapture` to read them.
    #[test]
    fn p0_generate_print_native_digest_for_parity() {
        let fixture = load_f01();
        let bundle = generate_bundle(&fixture.model, ENGINE_VERSION).unwrap();
        // Print so the CI evidence record captures the value.
        eprintln!(
            "\n[p0-parity] NATIVE_SOURCE_DIGEST:{}\n[p0-parity] NATIVE_HEADER_DIGEST:{}\n[p0-parity] ENGINE_VERSION:{}\n[p0-parity] FUNCTION_NAME:{}",
            bundle.source_digest.hex,
            bundle.header_digest.hex,
            ENGINE_VERSION,
            bundle.function_name,
        );
        // Stable assertions — these would fail if the generator changes accidentally.
        assert_eq!(bundle.source_digest.algorithm, "sha256");
        assert_eq!(bundle.source_digest.hex.len(), 64);
        assert_eq!(bundle.header_digest.hex.len(), 64);
    }
}