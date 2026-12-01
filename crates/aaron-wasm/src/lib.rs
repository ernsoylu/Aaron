//! Aaron Wasm target wrapper.
//!
//! T02: exposes the C generator and harness generator from `aaron-core` to the
//! browser engine worker via a JSON-in / JSON-out API.
//!
//! The public surface is intentionally narrow for P0:
//!
//! ## `generate_bundle_json(request_json: &str) -> String`
//!
//! Takes a JSON `GenerateRequest` and returns a JSON `GenerateResponse`.
//! This runs in the browser Engine Worker and never touches the DOM.
//!
//! ### Request
//! ```json
//! {
//!   "protocol_version": "aaron/1.0.0",
//!   "job_id": "<uuid>",
//!   "model": { ... }          // schema types::Model
//! }
//! ```
//!
//! ### Response (success)
//! ```json
//! {
//!   "protocol_version": "aaron/1.0.0",
//!   "job_id": "<uuid>",
//!   "status": "ok",
//!   "function_name": "NestedSubtraction",
//!   "source": "/* aaron_gen ... */\n...",
//!   "header": "#ifndef ...",
//!   "source_digest": { "algorithm": "sha256", "hex": "..." },
//!   "header_digest": { "algorithm": "sha256", "hex": "..." }
//! }
//! ```
//!
//! ### Response (error)
//! ```json
//! {
//!   "protocol_version": "aaron/1.0.0",
//!   "job_id": "<uuid>",
//!   "status": "error",
//!   "error": "<message>"
//! }
//! ```
//!
//! ## `get_engine_version() -> &'static str`
//!
//! Returns the engine version string for host identification.

pub use aaron_core as core;

use aaron_core::{
    codegen::{generate_bundle, generate_p1_bundle},
    schema::types::Model,
};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Message schema (versioned)
// ---------------------------------------------------------------------------

pub const PROTOCOL_VERSION: &str = "aaron/1.0.0";

/// Re-export the shared engine version so tests and callers use the same string.
/// This constant equals `aaron_core::ENGINE_VERSION` ("0.1.0-t02").
pub const ENGINE_VERSION: &str = aaron_core::ENGINE_VERSION;

/// Generate request message.
#[derive(Debug, Deserialize)]
pub struct GenerateRequest {
    pub protocol_version: String,
    pub job_id: String,
    pub model: Model,
}

/// Generate response message.
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum GenerateResponse {
    Ok {
        protocol_version: String,
        job_id: String,
        function_name: String,
        source: String,
        header: String,
        source_digest: aaron_core::schema::fingerprint::SemanticDigest,
        header_digest: aaron_core::schema::fingerprint::SemanticDigest,
    },
    Error {
        protocol_version: String,
        job_id: String,
        error: String,
    },
}

/// P1 generate response message (extends P0 with harness skeleton and fingerprint).
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum GenerateP1Response {
    Ok {
        protocol_version: String,
        job_id: String,
        function_name: String,
        source: String,
        header: String,
        harness_skeleton: String,
        source_digest: aaron_core::schema::fingerprint::SemanticDigest,
        header_digest: aaron_core::schema::fingerprint::SemanticDigest,
        harness_digest: aaron_core::schema::fingerprint::SemanticDigest,
        build_fingerprint_digest: aaron_core::schema::fingerprint::SemanticDigest,
        is_stateful: bool,
    },
    Error {
        protocol_version: String,
        job_id: String,
        error: String,
    },
}

// ---------------------------------------------------------------------------
// Core generation function
// ---------------------------------------------------------------------------

/// Process a JSON `GenerateRequest` and return a JSON `GenerateResponse`.
///
/// This is the single entry point exposed to the browser Engine Worker.
/// It is `no_std`-compatible in its logic (no I/O, no heap growth beyond
/// the JSON encoding), suitable for a browser Wasm module.
pub fn generate_bundle_json(request_json: &str) -> String {
    let req: GenerateRequest = match serde_json::from_str(request_json) {
        Ok(r) => r,
        Err(e) => {
            let resp = GenerateResponse::Error {
                protocol_version: PROTOCOL_VERSION.to_string(),
                job_id: "unknown".to_string(),
                error: format!("request parse error: {e}"),
            };
            return serde_json::to_string(&resp).unwrap_or_default();
        }
    };

    if req.protocol_version != PROTOCOL_VERSION {
        let resp = GenerateResponse::Error {
            protocol_version: PROTOCOL_VERSION.to_string(),
            job_id: req.job_id,
            error: format!(
                "unsupported protocol version {:?}; expected {:?}",
                req.protocol_version, PROTOCOL_VERSION
            ),
        };
        return serde_json::to_string(&resp).unwrap_or_default();
    }

    match generate_bundle(&req.model, ENGINE_VERSION) {
        Ok(bundle) => {
            let resp = GenerateResponse::Ok {
                protocol_version: PROTOCOL_VERSION.to_string(),
                job_id: req.job_id,
                function_name: bundle.function_name,
                source: bundle.source,
                header: bundle.header,
                source_digest: bundle.source_digest,
                header_digest: bundle.header_digest,
            };
            serde_json::to_string(&resp).unwrap_or_default()
        }
        Err(e) => {
            let resp = GenerateResponse::Error {
                protocol_version: PROTOCOL_VERSION.to_string(),
                job_id: req.job_id,
                error: e.to_string(),
            };
            serde_json::to_string(&resp).unwrap_or_default()
        }
    }
}

/// Return the engine version string.
pub fn get_engine_version() -> &'static str {
    ENGINE_VERSION
}

/// Process a JSON `GenerateRequest` using the full P1 generator and return a JSON response.
///
/// Supports all P1 block kinds; returns harness skeleton and Build_Fingerprint.
pub fn generate_p1_bundle_json(request_json: &str) -> String {
    let req: GenerateRequest = match serde_json::from_str(request_json) {
        Ok(r) => r,
        Err(e) => {
            let resp = GenerateP1Response::Error {
                protocol_version: PROTOCOL_VERSION.to_string(),
                job_id: "unknown".to_string(),
                error: format!("request parse error: {e}"),
            };
            return serde_json::to_string(&resp).unwrap_or_default();
        }
    };

    if req.protocol_version != PROTOCOL_VERSION {
        let resp = GenerateP1Response::Error {
            protocol_version: PROTOCOL_VERSION.to_string(),
            job_id: req.job_id,
            error: format!(
                "unsupported protocol version {:?}; expected {:?}",
                req.protocol_version, PROTOCOL_VERSION
            ),
        };
        return serde_json::to_string(&resp).unwrap_or_default();
    }

    match generate_p1_bundle(&req.model, ENGINE_VERSION) {
        Ok(bundle) => {
            let resp = GenerateP1Response::Ok {
                protocol_version: PROTOCOL_VERSION.to_string(),
                job_id: req.job_id,
                function_name: bundle.function_name,
                source: bundle.source,
                header: bundle.header,
                harness_skeleton: bundle.harness_skeleton,
                source_digest: bundle.source_digest,
                header_digest: bundle.header_digest,
                harness_digest: bundle.harness_digest,
                build_fingerprint_digest: bundle.build_fingerprint_digest,
                is_stateful: bundle.is_stateful,
            };
            serde_json::to_string(&resp).unwrap_or_default()
        }
        Err(e) => {
            let resp = GenerateP1Response::Error {
                protocol_version: PROTOCOL_VERSION.to_string(),
                job_id: req.job_id,
                error: e.to_string(),
            };
            serde_json::to_string(&resp).unwrap_or_default()
        }
    }
}

// ---------------------------------------------------------------------------
// Model interface, MIL simulation and MIL test runs (test harness editor)
// ---------------------------------------------------------------------------

use aaron_core::harness::{run_case_mil, simulate_case_mil, suite_from_json, AssessmentVerdict, ExecutionOutcome};
use aaron_core::schema::types::{BlockKind, PortDirection};
use aaron_core::validate::validate_model;
use serde_json::{json, Value};

fn err_json(e: impl std::fmt::Display) -> String {
    json!({ "status": "error", "error": e.to_string() }).to_string()
}

/// Parse `{ "model": … }` and validate it into an IR graph.
fn model_and_graph(req: &Value) -> Result<(Model, aaron_core::ir::IrGraph), String> {
    let model: Model = serde_json::from_value(req["model"].clone()).map_err(|e| format!("invalid model: {e}"))?;
    let graph = validate_model(&model).map_err(|d| {
        d.iter().map(|x| format!("{}: {}", x.code, x.message)).collect::<Vec<_>>().join("; ")
    })?;
    Ok((model, graph))
}

/// `{ model }` → the function interface a test harness binds to:
/// `{ status, inputs: [{port_id, name, type}], output: {signal_id, name, type},
///    params: [{param_id, name, type}] }` (inputs in call order).
pub fn model_interface_json(request_json: &str) -> String {
    let run = || -> Result<Value, String> {
        let req: Value = serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
        let (model, graph) = model_and_graph(&req)?;
        let out_of = |b: &aaron_core::schema::types::Block| b.ports.iter().find(|p| p.direction == PortDirection::Out).cloned();
        let inputs: Vec<Value> = graph
            .input_port_ids
            .iter()
            .filter_map(|pid| {
                let b = model.blocks.iter().find(|b| b.kind == BlockKind::Inport && b.ports.iter().any(|p| &p.id == pid))?;
                Some(json!({ "port_id": pid, "name": b.name, "type": out_of(b)?.signal_type }))
            })
            .collect();
        let out_name = model.blocks.iter().find(|b| b.kind == BlockKind::Outport).map(|b| b.name.clone()).unwrap_or_default();
        let params: Vec<Value> = model
            .blocks
            .iter()
            .filter(|b| b.kind == BlockKind::Parameter)
            .filter_map(|b| Some(json!({ "param_id": b.parameters.get("param_id")?, "name": b.name, "type": out_of(b)?.signal_type })))
            .collect();
        Ok(json!({
            "status": "ok",
            "inputs": inputs,
            "output": { "signal_id": graph.output_signal, "name": out_name, "type": graph.output_type },
            "params": params,
        }))
    };
    run().map_or_else(err_json, |v| v.to_string())
}

/// `{ model, case, calibration }` → `{ status, output_signal, outputs: [value per tick] }`.
/// `case` uses the `.test` case format; expectations are ignored.
pub fn simulate_json(request_json: &str) -> String {
    let run = || -> Result<Value, String> {
        let req: Value = serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
        let (model, graph) = model_and_graph(&req)?;
        let mut case = req["case"].clone();
        case["expectations"] = json!({});
        let (suite, cal) = suite_from_json(&json!({ "id": "simulate", "cases": [case] }), &model, &graph, &req["calibration"])?;
        let trace = simulate_case_mil(&graph, &cal, &suite.cases[0])?;
        Ok(json!({
            "status": "ok",
            "output_signal": graph.output_signal,
            "outputs": trace.iter().map(|v| v.to_json()).collect::<Vec<_>>(),
        }))
    };
    run().map_or_else(err_json, |v| v.to_string())
}

/// `{ model, suite, calibration }` → per case: verdict (`pass` | `fail` |
/// `unassessed` | `error`), first failing tick, mismatches and the actual trace.
pub fn run_suite_json(request_json: &str) -> String {
    let run = || -> Result<Value, String> {
        let req: Value = serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
        let (model, graph) = model_and_graph(&req)?;
        let (suite, cal) = suite_from_json(&req["suite"], &model, &graph, &req["calibration"])?;
        let cases: Vec<Value> = suite
            .cases
            .iter()
            .map(|case| {
                let v = run_case_mil(&graph, &cal, case);
                let actual = simulate_case_mil(&graph, &cal, case).unwrap_or_default();
                let mut r = json!({
                    "case_id": case.id,
                    "assessed": v.total_assessed,
                    "unassessed": v.total_unassessed,
                    "actual": actual.iter().map(|x| x.to_json()).collect::<Vec<_>>(),
                    "mismatches": [],
                });
                match (&v.execution, &v.assessment) {
                    (ExecutionOutcome::StructuralFailure { reason }, _) => {
                        r["verdict"] = json!("error");
                        r["error"] = json!(reason);
                    }
                    (_, AssessmentVerdict::Pass) => r["verdict"] = json!("pass"),
                    (_, AssessmentVerdict::Fail { mismatches, first_mismatch_tick, .. }) => {
                        r["verdict"] = json!("fail");
                        r["first_failing_tick"] = json!(first_mismatch_tick);
                        r["mismatches"] = mismatches
                            .iter()
                            .map(|m| json!({ "tick": m.tick, "expected": m.expected.to_json(), "actual": m.actual.to_json() }))
                            .collect();
                    }
                    (exec, _) if !matches!(exec, ExecutionOutcome::Completed) => {
                        r["verdict"] = json!("error");
                        r["error"] = json!(format!("{exec:?}"));
                    }
                    _ => r["verdict"] = json!("unassessed"),
                }
                r
            })
            .collect();
        Ok(json!({ "status": "ok", "suite_id": suite.id, "output_signal": graph.output_signal, "cases": cases }))
    };
    run().map_or_else(err_json, |v| v.to_string())
}

// ---------------------------------------------------------------------------
// wasm-bindgen bindings (enabled with the `wasm-bindgen-api` feature)
// ---------------------------------------------------------------------------

#[cfg(feature = "wasm-bindgen-api")]
mod wasm_api {
    use super::*;
    use wasm_bindgen::prelude::*;

    /// Browser-callable wrapper: JSON in, JSON out.
    #[wasm_bindgen]
    pub fn wasm_generate_bundle(request_json: &str) -> String {
        generate_bundle_json(request_json)
    }

    /// P1 generator: browser-callable wrapper.
    #[wasm_bindgen]
    pub fn wasm_generate_p1_bundle(request_json: &str) -> String {
        generate_p1_bundle_json(request_json)
    }

    /// Function interface (inputs, output, calibration parameters) of a model.
    #[wasm_bindgen]
    pub fn wasm_model_interface(request_json: &str) -> String {
        model_interface_json(request_json)
    }

    /// Run one stimulus case on the MIL interpreter and return the output trace.
    #[wasm_bindgen]
    pub fn wasm_simulate(request_json: &str) -> String {
        simulate_json(request_json)
    }

    /// Run a `.test` suite on the MIL interpreter.
    #[wasm_bindgen]
    pub fn wasm_run_suite(request_json: &str) -> String {
        run_suite_json(request_json)
    }

    /// Return the engine version for host identification (ARN-WASM-001.03).
    #[wasm_bindgen]
    pub fn wasm_engine_version() -> String {
        ENGINE_VERSION.to_string()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// y = u + k (u: i16 input, k: i16 calibration parameter).
    fn add_param_model() -> Value {
        let port = |id: &str, name: &str, dir: &str| json!({ "id": id, "name": name, "direction": dir, "signal_type": "i16", "direct_feedthrough": true });
        json!({
            "id": "m", "name": "AddK",
            "blocks": [
                { "id": "u", "kind": "inport", "name": "u", "ports": [port("u:o", "out", "out")], "parameters": {} },
                { "id": "k", "kind": "parameter", "name": "k", "ports": [port("k:o", "out", "out")], "parameters": { "param_id": "dd-k" } },
                { "id": "a", "kind": "add", "name": "sum", "ports": [port("a:x", "a", "in"), port("a:y", "b", "in"), port("a:o", "out", "out")], "parameters": {} },
                { "id": "y", "kind": "outport", "name": "y", "ports": [port("y:i", "in", "in")], "parameters": {} }
            ],
            "connections": [
                { "id": "c1", "from_port": "u:o", "to_port": "a:x" },
                { "id": "c2", "from_port": "k:o", "to_port": "a:y" },
                { "id": "c3", "from_port": "a:o", "to_port": "y:i" }
            ]
        })
    }

    #[test]
    fn interface_simulate_and_run_suite() {
        let model = add_param_model();
        let iface: Value = serde_json::from_str(&model_interface_json(&json!({ "model": model }).to_string())).unwrap();
        assert_eq!(iface["status"], "ok", "{iface}");
        assert_eq!(iface["inputs"][0]["port_id"], "u:o");
        assert_eq!(iface["output"]["signal_id"], "a:o");
        assert_eq!(iface["params"][0]["param_id"], "dd-k");

        // Step stimulus 1 → 5 at tick 2 (ZOH), k = 10.
        let case = json!({ "id": "c", "tick_count": 4, "stimuli": { "u:o": [{ "tick": 0, "value": 1 }, { "tick": "2", "value": 5 }] } });
        let sim: Value = serde_json::from_str(&simulate_json(
            &json!({ "model": model, "case": case, "calibration": { "dd-k": 10 } }).to_string(),
        )).unwrap();
        assert_eq!(sim["outputs"], json!([11, 11, 15, 15]), "{sim}");

        // Baseline passes; one edited expectation fails at that tick; suite calibration overrides.
        let mut c2 = case.clone();
        c2["id"] = json!("c2");
        c2["expectations"] = json!({ "a:o": [{ "tick": 0, "value": 11 }, { "tick": 3, "value": 99 }] });
        let mut c1 = case.clone();
        c1["expectations"] = json!({ "a:o": [{ "tick": 0, "value": 11 }, { "tick": 3, "value": 15 }] });
        let run = |suite: Value| -> Value {
            serde_json::from_str(&run_suite_json(&json!({ "model": model, "suite": suite, "calibration": { "dd-k": 10 } }).to_string())).unwrap()
        };
        let r = run(json!({ "id": "s", "cases": [c1, c2, case] }));
        assert_eq!(r["cases"][0]["verdict"], "pass", "{r}");
        assert_eq!(r["cases"][1]["verdict"], "fail");
        assert_eq!(r["cases"][1]["first_failing_tick"], 3);
        assert_eq!(r["cases"][1]["mismatches"][0]["actual"], 15);
        assert_eq!(r["cases"][2]["verdict"], "unassessed");
        assert_eq!(r["cases"][2]["actual"], json!([11, 11, 15, 15]));
        let r = run(json!({ "id": "s", "initial_calibration": { "dd-k": 0 }, "cases": [case] }));
        assert_eq!(r["cases"][0]["actual"][0], 1, "suite initial_calibration wins");

        // Errors are reported, not panics.
        for (req, want) in [
            (json!({ "model": model, "case": case, "calibration": {} }), "no calibration value"),
            (json!({ "model": model, "case": { "id": "x", "tick_count": 1, "stimuli": { "nope": [] } }, "calibration": { "dd-k": 1 } }), "unknown input port"),
            (json!({ "model": model, "case": { "id": "x", "tick_count": 1, "stimuli": { "u:o": [{ "tick": 0, "value": 70000 }] } }, "calibration": { "dd-k": 1 } }), "out of"),
            (json!({ "model": model, "case": { "id": "x", "tick_count": 2, "stimuli": {} }, "calibration": { "dd-k": 1 } }), "no stimulus for input port 'u:o'"),
            (json!({ "model": model, "case": { "id": "x", "tick_count": 2, "stimuli": { "u:o": [{ "tick": 1, "value": 1 }] } }, "calibration": { "dd-k": 1 } }), "missing initial stimulus"),
        ] {
            let v: Value = serde_json::from_str(&simulate_json(&req.to_string())).unwrap();
            assert_eq!(v["status"], "error");
            assert!(v["error"].as_str().unwrap().contains(want), "{v}");
        }
    }

    const F01_JSON: &str = include_str!("../../../fixtures/f01-real-c-pipeline.json");

    fn f01_model() -> Model {
        let fixture: aaron_core::schema::types::F01FixtureDocument =
            serde_json::from_str(F01_JSON).unwrap();
        fixture.model
    }

    #[test]
    fn wasm_generate_bundle_json_ok() {
        let model = f01_model();
        let req = serde_json::json!({
            "protocol_version": "aaron/1.0.0",
            "job_id": "test-job-1",
            "model": model
        });
        let resp_str = generate_bundle_json(&req.to_string());
        let resp: serde_json::Value = serde_json::from_str(&resp_str).unwrap();

        assert_eq!(resp["status"], "ok");
        assert_eq!(resp["job_id"], "test-job-1");
        assert_eq!(resp["function_name"], "NestedSubtraction");
        assert!(resp["source"].as_str().unwrap().contains("NestedSubtraction"));
        assert!(
            resp["source"].as_str().unwrap().contains("_Static_assert"),
            "Wasm-generated source must contain _Static_assert"
        );
        assert_eq!(
            resp["source_digest"]["algorithm"], "sha256",
            "source_digest must have sha256 algorithm"
        );
    }

    #[test]
    fn wasm_generate_bundle_json_wrong_protocol_version() {
        let model = f01_model();
        let req = serde_json::json!({
            "protocol_version": "aaron/99.0.0",
            "job_id": "test-job-bad-version",
            "model": model
        });
        let resp_str = generate_bundle_json(&req.to_string());
        let resp: serde_json::Value = serde_json::from_str(&resp_str).unwrap();
        assert_eq!(resp["status"], "error");
        assert!(
            resp["error"].as_str().unwrap().contains("unsupported protocol version"),
        );
    }

    #[test]
    fn wasm_generate_bundle_json_bad_request_format() {
        let resp_str = generate_bundle_json("not-json");
        let resp: serde_json::Value = serde_json::from_str(&resp_str).unwrap();
        assert_eq!(resp["status"], "error");
        assert!(resp["error"].as_str().unwrap().contains("parse error"));
    }

    #[test]
    fn wasm_engine_version_non_empty() {
        assert!(!get_engine_version().is_empty());
    }

    #[test]
    fn wasm_generate_bundle_json_deterministic() {
        let model = f01_model();
        let req = serde_json::json!({
            "protocol_version": "aaron/1.0.0",
            "job_id": "job-det-1",
            "model": model
        });
        let r1 = generate_bundle_json(&req.to_string());
        let r2 = generate_bundle_json(&req.to_string());
        let v1: serde_json::Value = serde_json::from_str(&r1).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&r2).unwrap();
        assert_eq!(v1["source"], v2["source"], "source must be deterministic");
        assert_eq!(
            v1["source_digest"], v2["source_digest"],
            "source_digest must be deterministic"
        );
    }

    #[test]
    fn wasm_p1_generate_limit_fan_demand() {
        use aaron_core::interpreter::model_builders::limit_fan_demand_model;
        let model = limit_fan_demand_model();
        let req = serde_json::json!({
            "protocol_version": "aaron/1.0.0",
            "job_id": "p1-lfd",
            "model": model
        });
        let resp_str = generate_p1_bundle_json(&req.to_string());
        let resp: serde_json::Value = serde_json::from_str(&resp_str).unwrap();

        assert_eq!(resp["status"], "ok", "P1 LimitFanDemand generation must succeed");
        assert_eq!(resp["function_name"], "LimitFanDemand");
        assert!(resp["is_stateful"].as_bool() == Some(false));
        // Exact prototype from design section 6
        assert!(
            resp["header"]
                .as_str()
                .unwrap()
                .contains("uint8_t LimitFanDemand(int16_t request_pct);"),
            "header must contain exact prototype"
        );
        assert!(
            resp["source"].as_str().unwrap().contains("_Static_assert"),
            "source must have _Static_assert"
        );
        assert!(
            resp["build_fingerprint_digest"]["hex"]
                .as_str()
                .map(|h| h.len() == 64)
                .unwrap_or(false),
            "build fingerprint digest must be 64-char hex"
        );
    }

    #[test]
    fn wasm_p1_generate_flag_at_bit7() {
        use aaron_core::interpreter::model_builders::flag_at_bit7_model;
        let model = flag_at_bit7_model();
        let req = serde_json::json!({
            "protocol_version": "aaron/1.0.0",
            "job_id": "p1-fab7",
            "model": model
        });
        let resp_str = generate_p1_bundle_json(&req.to_string());
        let resp: serde_json::Value = serde_json::from_str(&resp_str).unwrap();

        assert_eq!(resp["status"], "ok");
        assert_eq!(resp["function_name"], "FlagAtBit7");
        assert!(
            resp["header"]
                .as_str()
                .unwrap()
                .contains("bool FlagAtBit7(uint8_t value);"),
            "header must have exact prototype"
        );
    }

    #[test]
    fn wasm_p1_generate_fan_latch() {
        use aaron_core::interpreter::model_builders::fan_latch_model;
        let model = fan_latch_model();
        let req = serde_json::json!({
            "protocol_version": "aaron/1.0.0",
            "job_id": "p1-fl",
            "model": model
        });
        let resp_str = generate_p1_bundle_json(&req.to_string());
        let resp: serde_json::Value = serde_json::from_str(&resp_str).unwrap();

        assert_eq!(resp["status"], "ok");
        assert_eq!(resp["function_name"], "FanLatch");
        assert!(resp["is_stateful"].as_bool() == Some(true), "FanLatch must be stateful");

        let hdr = resp["header"].as_str().unwrap();
        assert!(hdr.contains("FanLatch_State"), "must have State typedef");
        assert!(hdr.contains("FanLatch_In"), "must have In typedef");
        assert!(hdr.contains("FanLatch_Cal"), "must have Cal typedef");
        assert!(hdr.contains("FanLatch_Out"), "must have Out typedef");
        assert!(
            hdr.contains("void FanLatch_Init(FanLatch_State *state);"),
            "must have _Init"
        );
        assert!(
            hdr.contains("void FanLatch_Step(FanLatch_State *state, const FanLatch_In *in,"),
            "must have _Step"
        );
        // Harness skeleton must be present
        assert!(
            resp["harness_skeleton"]
                .as_str()
                .unwrap()
                .contains("FanLatch_Init("),
            "harness skeleton must reference _Init"
        );
    }
}
