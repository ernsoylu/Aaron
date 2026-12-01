//! Identity and fingerprint types for Aaron artifacts.
//!
//! Five layered identities (design section 4):
//!   SemanticDigest  — validated model with stable IDs, excludes layout/overlays
//!   SourceDigest    — exact emitted C source/header bytes
//!   BuildFingerprint — all compiler inputs; known before compilation
//!   BinaryDigest    — exact compiled artifact bytes
//!   RunFingerprint  — build identity + backend + vectors + calibration + oracle
//!
//! All digests use SHA-256 over versioned canonical manifests.
//! Timestamps, host paths and presentation metadata are excluded.
//!
//! T01: stubs only. Digest computation is wired up in T02.

use serde::{Deserialize, Serialize};

/// A SHA-256 hex digest over a versioned canonical manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticDigest {
    /// Hash algorithm. Currently always `"sha256"`.
    pub algorithm: String,
    /// Lowercase hexadecimal digest (64 chars for SHA-256).
    pub hex: String,
}

impl SemanticDigest {
    /// Return a 64-zero placeholder for use in stubs and tests.
    pub fn placeholder() -> Self {
        SemanticDigest {
            algorithm: "sha256".to_string(),
            hex: "0".repeat(64),
        }
    }
}

/// Execution backend for a test run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunBackend {
    /// Model-in-the-loop via the Reference_Interpreter.
    Mil,
    /// Software-in-the-loop via compiled C under a named host configuration.
    Sil,
}

/// Build_Fingerprint: SHA-256 over all compilation inputs.
/// Available before compilation; the resulting binary has a separate binary digest.
/// A source digest alone is NOT a build fingerprint.
///
/// All identity fields are `None` in T01; full population is T02's job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildFingerprint {
    /// Schema version for this fingerprint format.
    pub schema_version: String,
    /// Digest of the canonical emitted C source and headers.
    pub source_digest: Option<SemanticDigest>,
    /// Digest of the generated C test harness source.
    pub harness_digest: Option<SemanticDigest>,
    /// Digest of the generated C adapter source.
    pub adapter_digest: Option<SemanticDigest>,
    /// Compiler identity, e.g. `"clang/18.1.6"`.
    pub compiler_identity: Option<String>,
    /// Linker identity.
    pub linker_identity: Option<String>,
    /// Sysroot digest.
    pub sysroot_digest: Option<SemanticDigest>,
    /// Runtime library digest.
    pub runtime_digest: Option<SemanticDigest>,
    /// Target triple, e.g. `"wasm32-unknown-unknown"`.
    pub target_triple: Option<String>,
    /// Compiler and linker flags.
    pub flags: Vec<String>,
}

impl BuildFingerprint {
    /// Construct a stub fingerprint for T01 scaffolding.
    pub fn stub() -> Self {
        BuildFingerprint {
            schema_version: "aaron/1.0.0".to_string(),
            source_digest: None,
            harness_digest: None,
            adapter_digest: None,
            compiler_identity: None,
            linker_identity: None,
            sysroot_digest: None,
            runtime_digest: None,
            target_triple: None,
            flags: vec![],
        }
    }
}

/// Run_Fingerprint: uniquely identifies a test execution.
/// Excludes wall-clock timestamps, durations and host paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunFingerprint {
    /// Schema version for this fingerprint format.
    pub schema_version: String,
    /// Digest of the BuildFingerprint (SIL) or semantic/engine identity (MIL).
    pub build_or_semantic_digest: Option<SemanticDigest>,
    /// Execution backend.
    pub backend: RunBackend,
    /// Digest of initial state snapshot.
    pub initial_state_digest: Option<SemanticDigest>,
    /// Digest of input vector timeline.
    pub vector_digest: Option<SemanticDigest>,
    /// Calibration revision identifier.
    pub calibration_revision: Option<String>,
    /// Oracle/expected-value revision identifier.
    pub oracle_revision: Option<String>,
}

impl RunFingerprint {
    /// Construct a stub run fingerprint for T01 scaffolding.
    pub fn stub(backend: RunBackend) -> Self {
        RunFingerprint {
            schema_version: "aaron/1.0.0".to_string(),
            build_or_semantic_digest: None,
            backend,
            initial_state_digest: None,
            vector_digest: None,
            calibration_revision: None,
            oracle_revision: None,
        }
    }
}
