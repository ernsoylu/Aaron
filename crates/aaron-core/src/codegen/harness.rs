//! Test harness generator for Aaron function models.
//!
//! Generates a typed C test driver that:
//! - Runs each test vector from the fixture.
//! - For `must_pass = true` vectors: asserts actual == expected; exits non-zero on failure.
//! - For `must_pass = false` vectors (wrong expectations): asserts actual ≠ expected;
//!   reports that the wrong expectation was correctly detected as an assertion failure.
//!
//! The combined harness exits 0 only when ALL vectors produce their required outcome
//! (pass-cases pass and fail-cases correctly detect the mismatch).

use crate::schema::types::{F01FixtureDocument, PortDirection, ScalarType, StableId, TestVector};
use std::collections::HashMap;

/// Per-vector verdict from the harness.
#[derive(Debug, Clone, PartialEq)]
pub enum VectorVerdict {
    /// must_pass=true and actual == expected.
    Pass,
    /// must_pass=true but actual ≠ expected.
    AssertionFailure { expected: i64, actual: i64, tick: u64 },
    /// must_pass=false and actual ≠ expected (wrong expectation correctly detected).
    FailureDetected { expected: i64, actual: i64, tick: u64 },
    /// must_pass=false but actual == expected (failure NOT detected — harness error).
    FailureNotDetected { value: i64, tick: u64 },
}

/// Verdicts collected from a harness run (populated by parsing harness stdout).
#[derive(Debug, Clone)]
pub struct HarnessVerdicts {
    pub verdicts: HashMap<String, VectorVerdict>,
}

impl HarnessVerdicts {
    /// Return `true` if every verdict is in a "harness success" state:
    /// - Pass vectors passed.
    /// - Fail vectors had their failure correctly detected.
    pub fn all_harness_ok(&self) -> bool {
        self.verdicts.values().all(|v| {
            matches!(v, VectorVerdict::Pass | VectorVerdict::FailureDetected { .. })
        })
    }
}

// ---------------------------------------------------------------------------
// Harness C text generation
// ---------------------------------------------------------------------------

/// Generate a C test harness for the F01 fixture against `function_name`.
///
/// The harness:
/// 1. Includes the generated header.
/// 2. Implements a `run_vector()` helper.
/// 3. Has a `main()` that runs every test vector.
/// 4. Exits 0 when all required outcomes are achieved.
pub fn generate_harness(fixture: &F01FixtureDocument, function_name: &str) -> String {
    // Same C names the generator emits (deduplicated, valid identifiers).
    let model = super::p1_generator::with_unique_c_names(&fixture.model);
    // Find the inport blocks sorted by stable ID (same order as generator parameter list).
    let mut inport_blocks: Vec<_> = model
        .blocks
        .iter()
        .filter(|b| b.kind == crate::schema::types::BlockKind::Inport)
        .collect();
    inport_blocks.sort_by_key(|b| b.id.as_str());

    // Build a map from inport block ID → parameter name.
    let inport_params: Vec<(StableId, ScalarType, String)> = inport_blocks
        .iter()
        .map(|b| {
            let out_port = b
                .ports
                .iter()
                .find(|p| p.direction == PortDirection::Out)
                .unwrap();
            (
                out_port.id.clone(),
                out_port.signal_type.clone(),
                b.name.clone(),
            )
        })
        .collect();

    // Find the outport.
    let outport = model
        .blocks
        .iter()
        .find(|b| b.kind == crate::schema::types::BlockKind::Outport)
        .expect("model must have an outport");
    let out_in_port = outport
        .ports
        .iter()
        .find(|p| p.direction == PortDirection::In)
        .unwrap();
    let ret_type = &out_in_port.signal_type;
    let ret_c = c_type_name(ret_type);

    // Build a map: port_id → (block_name, param_name) for inports, to look up input values.
    let out_port_to_param: HashMap<StableId, String> = inport_params
        .iter()
        .map(|(port_id, _, name)| (port_id.clone(), name.clone()))
        .collect();

    // Output port ID of the outport's input port (the result port).
    let result_port_id = out_in_port.id.clone();

    let mut s = String::new();
    s.push_str("/* Aaron F01 test harness — generated */\n");
    s.push_str(&format!("#include \"{function_name}.h\"\n"));
    s.push('\n');
    s.push_str("#include <stdint.h>\n");
    s.push_str("#include <stdbool.h>\n");
    s.push_str("#include <stdio.h>\n");
    s.push_str("#include <stdlib.h>\n");
    s.push('\n');

    // Build call site and runner function.
    let param_types: Vec<String> = inport_params
        .iter()
        .map(|(_, ty, name)| format!("{} {}", c_type_name(ty), name))
        .collect();
    let param_names: Vec<String> = inport_params
        .iter()
        .map(|(_, _, name)| name.clone())
        .collect();
    let call_params = param_names.join(", ");

    // runner parameters: each input, plus expected and must_pass flag.
    let all_params: Vec<String> = {
        let mut v = param_types.clone();
        v.push(format!("{ret_c} expected"));
        v.push("int must_pass".to_string());
        v.push("const char *id".to_string());
        v.push("uint64_t fail_at_tick".to_string());
        v
    };
    let runner_sig = all_params.join(", ");

    s.push_str(&format!(
        "static int run_vector({runner_sig})\n{{\n"
    ));
    s.push_str(&format!(
        "    {ret_c} actual = {function_name}({call_params});\n"
    ));
    s.push_str("    if (must_pass) {\n");
    s.push_str("        if (actual == expected) {\n");
    // Use PRId64 workaround: cast both to long long for printf portability.
    s.push_str(
        "            printf(\"PASS %s: actual=%lld expected=%lld\\n\", \
         id, (long long)actual, (long long)expected);\n",
    );
    s.push_str("            return 0;\n");
    s.push_str("        } else {\n");
    s.push_str(&format!(
        "            printf(\"FAIL %s: actual=%lld expected=%lld (tick %llu)\\n\", \
         id, (long long)actual, (long long)expected, (unsigned long long)fail_at_tick);\n"
    ));
    s.push_str("            return 1;\n");
    s.push_str("        }\n");
    s.push_str("    } else {\n");
    // must_pass == false: failure is EXPECTED.
    // The harness succeeds when actual ≠ expected (wrong expectation was detected).
    s.push_str("        if (actual != expected) {\n");
    s.push_str(
        "            printf(\"FAIL_DETECTED %s: actual=%lld != expected=%lld \
         (assertion failure correctly detected at tick %llu)\\n\", \
         id, (long long)actual, (long long)expected, (unsigned long long)fail_at_tick);\n",
    );
    s.push_str("            return 0;\n");
    s.push_str("        } else {\n");
    s.push_str(
        "            printf(\"ERROR %s: expected assertion failure but actual=%lld == expected=%lld\\n\", \
         id, (long long)actual, (long long)expected);\n",
    );
    s.push_str("            return 1;\n");
    s.push_str("        }\n");
    s.push_str("    }\n");
    s.push_str("}\n\n");

    // main()
    s.push_str("int main(void)\n{\n");
    s.push_str("    int failures = 0;\n\n");

    for tv in &fixture.test_vectors {
        let call = build_vector_call(
            tv,
            &out_port_to_param,
            &result_port_id,
            &inport_params,
            ret_type,
        );
        s.push_str(&format!("    /* {}: {} */\n", tv.id, tv.description));
        s.push_str(&format!("    failures += {call};\n\n"));
    }

    s.push_str("    if (failures == 0) {\n");
    s.push_str("        printf(\"ALL_HARNESS_PASS\\n\");\n");
    s.push_str("        return 0;\n");
    s.push_str("    } else {\n");
    s.push_str(
        "        printf(\"HARNESS_FAILURES %d\\n\", failures);\n",
    );
    s.push_str("        return 1;\n");
    s.push_str("    }\n");
    s.push_str("}\n");
    s
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn c_type_name(ty: &ScalarType) -> &'static str {
    match ty {
        ScalarType::Bool => "bool",
        ScalarType::I16 => "int16_t",
        ScalarType::U8 => "uint8_t",
    }
}

/// Build the `run_vector(...)` call expression for a test vector.
fn build_vector_call(
    tv: &TestVector,
    _out_port_to_param: &HashMap<StableId, String>,
    result_port_id: &StableId,
    inport_params: &[(StableId, ScalarType, String)],
    ret_type: &ScalarType,
) -> String {
    // Extract input values in parameter order.
    let input_args: Vec<String> = inport_params
        .iter()
        .map(|(port_id, ty, _)| {
            if let Some(sample) = tv.inputs.get(port_id) {
                format_literal(&sample.value, ty)
            } else {
                // Default zero for missing inputs.
                "0".to_string()
            }
        })
        .collect();

    // Extract expected output value.
    let expected_arg = if let Some(sample) = tv.expected.get(result_port_id) {
        format_literal(&sample.value, ret_type)
    } else {
        "0".to_string()
    };

    // Tick for the wrong-expectation failure.
    let tick_arg = tv
        .must_fail_at_tick
        .as_ref()
        .and_then(|t| t.to_u64().ok())
        .unwrap_or(0);

    let must_pass_arg = if tv.must_pass { "1" } else { "0" };
    let id_arg = format!("\"{}\"", tv.id);

    let all_args: Vec<String> = {
        let mut v = input_args;
        v.push(expected_arg);
        v.push(must_pass_arg.to_string());
        v.push(id_arg);
        v.push(tick_arg.to_string());
        v
    };

    format!("run_vector({})", all_args.join(", "))
}

/// Format a JSON value as a C literal for the given type.
fn format_literal(value: &serde_json::Value, ty: &ScalarType) -> String {
    match ty {
        ScalarType::Bool => match value {
            serde_json::Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            serde_json::Value::Number(n) => {
                if n.as_i64().unwrap_or(0) != 0 { "true" } else { "false" }.to_string()
            }
            _ => "false".to_string(),
        },
        ScalarType::I16 => {
            let n = value.as_i64().unwrap_or(0);
            format!("(int16_t){n}")
        }
        ScalarType::U8 => {
            let n = value.as_u64().unwrap_or(0);
            format!("(uint8_t){n}")
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::types::F01FixtureDocument;

    const F01_JSON: &str = include_str!("../../../../fixtures/f01-real-c-pipeline.json");

    fn load_f01() -> F01FixtureDocument {
        serde_json::from_str(F01_JSON).unwrap()
    }

    #[test]
    fn harness_generates_valid_c_skeleton() {
        let fixture = load_f01();
        let harness = generate_harness(&fixture, "NestedSubtraction");
        assert!(harness.contains("#include \"NestedSubtraction.h\""));
        assert!(harness.contains("int main(void)"));
        assert!(harness.contains("failures += run_vector("));
        assert!(harness.contains("ALL_HARNESS_PASS"));
    }

    #[test]
    fn harness_includes_both_test_vectors() {
        let fixture = load_f01();
        let harness = generate_harness(&fixture, "NestedSubtraction");
        // Both vector IDs must appear in the harness.
        assert!(harness.contains("tv-pass"), "harness must reference tv-pass");
        assert!(
            harness.contains("tv-wrong-expected"),
            "harness must reference tv-wrong-expected"
        );
    }

    #[test]
    fn harness_uses_must_pass_zero_for_wrong_expectation() {
        let fixture = load_f01();
        let harness = generate_harness(&fixture, "NestedSubtraction");
        // The wrong-expectation vector must have must_pass=0.
        // Find the line that references tv-wrong-expected.
        let pos = harness
            .find("tv-wrong-expected")
            .expect("harness must mention tv-wrong-expected");
        // The run_vector call for this vector must contain ", 0, " (must_pass=0).
        // Check a reasonable window after the vector ID comment.
        let excerpt = &harness[pos..std::cmp::min(pos + 300, harness.len())];
        assert!(
            excerpt.contains(", 0,"),
            "tv-wrong-expected must have must_pass=0 in run_vector call, got: {excerpt}"
        );
    }

    #[test]
    fn harness_correct_expected_value_for_pass_vector() {
        let fixture = load_f01();
        let harness = generate_harness(&fixture, "NestedSubtraction");
        // tv-pass expects (int16_t)5.
        assert!(
            harness.contains("(int16_t)5"),
            "harness must pass expected value 5 for tv-pass"
        );
    }

    #[test]
    fn harness_wrong_expected_value_for_fail_vector() {
        let fixture = load_f01();
        let harness = generate_harness(&fixture, "NestedSubtraction");
        // tv-wrong-expected uses expected value 1 (the wrong result from reassociation).
        assert!(
            harness.contains("(int16_t)1"),
            "harness must pass wrong expected value 1 for tv-wrong-expected"
        );
    }
}
