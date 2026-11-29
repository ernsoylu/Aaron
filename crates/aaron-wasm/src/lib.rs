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
