//! Project document schema: types, fingerprints and canonical JSON.

pub mod canonical;
pub mod fingerprint;
pub mod types;

pub use canonical::{canonical_json_pretty, canonical_json_string, canonicalize, verify_canonical};
pub use fingerprint::{BuildFingerprint, RunBackend, RunFingerprint, SemanticDigest};
pub use types::*;

// ---------------------------------------------------------------------------
// Schema tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// F01 fixture JSON embedded at compile time for round-trip validation.
    const F01_JSON: &str =
        include_str!("../../../../fixtures/f01-real-c-pipeline.json");

    // -----------------------------------------------------------------------
    // Fixture builder
    // -----------------------------------------------------------------------

    fn sample(value: serde_json::Value) -> SignalSample {
        SignalSample {
            tick: TickCount::from_u64(0),
            value,
        }
    }

    fn make_f01_fixture() -> F01FixtureDocument {
        F01FixtureDocument {
            fixture_id: "f01-real-c-pipeline".to_string(),
            description: concat!(
                "Nested i16 subtraction graph proving a - (b - c) = 10 - (7 - 2) = 5. ",
                "Verifies correct operator associativity: the wrong result 1 from ",
                "(a - b) - c must be detected as a test failure."
            )
            .to_string(),
            manifest: ProjectManifest {
                schema_version: SCHEMA_VERSION.to_string(),
                project_id: "fixture-f01".to_string(),
                document_revision: "1".to_string(),
                entry_function: Some("model-nested-sub".to_string()),
                created_at: "2026-11-29T00:00:00Z".to_string(),
            },
            model: Model {
                id: "model-nested-sub".to_string(),
                name: "NestedSubtraction".to_string(),
                blocks: vec![
                    Block {
                        id: "blk-inport-a".to_string(),
                        kind: BlockKind::Inport,
                        name: "a".to_string(),
                        ports: vec![PortDescriptor {
                            id: "port-a-out".to_string(),
                            name: "out".to_string(),
                            direction: PortDirection::Out,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: false,
                        }],
                        parameters: serde_json::json!({}),
                    },
                    Block {
                        id: "blk-inport-b".to_string(),
                        kind: BlockKind::Inport,
                        name: "b".to_string(),
                        ports: vec![PortDescriptor {
                            id: "port-b-out".to_string(),
                            name: "out".to_string(),
                            direction: PortDirection::Out,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: false,
                        }],
                        parameters: serde_json::json!({}),
                    },
                    Block {
                        id: "blk-inport-c".to_string(),
                        kind: BlockKind::Inport,
                        name: "c".to_string(),
                        ports: vec![PortDescriptor {
                            id: "port-c-out".to_string(),
                            name: "out".to_string(),
                            direction: PortDirection::Out,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: false,
                        }],
                        parameters: serde_json::json!({}),
                    },
                    Block {
                        id: "blk-outport-result".to_string(),
                        kind: BlockKind::Outport,
                        name: "result".to_string(),
                        ports: vec![PortDescriptor {
                            id: "port-result-in".to_string(),
                            name: "in".to_string(),
                            direction: PortDirection::In,
                            signal_type: ScalarType::I16,
                            direct_feedthrough: true,
                        }],
                        parameters: serde_json::json!({}),
                    },
                    Block {
                        id: "blk-sub-inner".to_string(),
                        kind: BlockKind::Subtract,
                        name: "sub_inner".to_string(),
                        ports: vec![
                            PortDescriptor {
                                id: "port-sub-inner-in0".to_string(),
                                name: "minuend".to_string(),
                                direction: PortDirection::In,
                                signal_type: ScalarType::I16,
                                direct_feedthrough: true,
                            },
                            PortDescriptor {
                                id: "port-sub-inner-in1".to_string(),
                                name: "subtrahend".to_string(),
                                direction: PortDirection::In,
                                signal_type: ScalarType::I16,
                                direct_feedthrough: true,
                            },
                            PortDescriptor {
                                id: "port-sub-inner-out".to_string(),
                                name: "out".to_string(),
                                direction: PortDirection::Out,
                                signal_type: ScalarType::I16,
                                direct_feedthrough: true,
                            },
                        ],
                        parameters: serde_json::json!({}),
                    },
                    Block {
                        id: "blk-sub-outer".to_string(),
                        kind: BlockKind::Subtract,
                        name: "sub_outer".to_string(),
                        ports: vec![
                            PortDescriptor {
                                id: "port-sub-outer-in0".to_string(),
                                name: "minuend".to_string(),
                                direction: PortDirection::In,
                                signal_type: ScalarType::I16,
                                direct_feedthrough: true,
                            },
                            PortDescriptor {
                                id: "port-sub-outer-in1".to_string(),
                                name: "subtrahend".to_string(),
                                direction: PortDirection::In,
                                signal_type: ScalarType::I16,
                                direct_feedthrough: true,
                            },
                            PortDescriptor {
                                id: "port-sub-outer-out".to_string(),
                                name: "out".to_string(),
                                direction: PortDirection::Out,
                                signal_type: ScalarType::I16,
                                direct_feedthrough: true,
                            },
                        ],
                        parameters: serde_json::json!({}),
                    },
                ],
                connections: vec![
                    Connection {
                        id: "conn-b-to-sub-inner-in0".to_string(),
                        from_port: "port-b-out".to_string(),
                        to_port: "port-sub-inner-in0".to_string(),
                    },
                    Connection {
                        id: "conn-c-to-sub-inner-in1".to_string(),
                        from_port: "port-c-out".to_string(),
                        to_port: "port-sub-inner-in1".to_string(),
                    },
                    Connection {
                        id: "conn-a-to-sub-outer-in0".to_string(),
                        from_port: "port-a-out".to_string(),
                        to_port: "port-sub-outer-in0".to_string(),
                    },
                    Connection {
                        id: "conn-sub-inner-to-sub-outer-in1".to_string(),
                        from_port: "port-sub-inner-out".to_string(),
                        to_port: "port-sub-outer-in1".to_string(),
                    },
                    Connection {
                        id: "conn-sub-outer-to-result".to_string(),
                        from_port: "port-sub-outer-out".to_string(),
                        to_port: "port-result-in".to_string(),
                    },
                ],
            },
            test_vectors: vec![
                TestVector {
                    id: "tv-pass".to_string(),
                    description: "Correct result: a - (b - c) = 10 - (7 - 2) = 5".to_string(),
                    inputs: BTreeMap::from([
                        ("port-a-out".to_string(), sample(serde_json::json!(10))),
                        ("port-b-out".to_string(), sample(serde_json::json!(7))),
                        ("port-c-out".to_string(), sample(serde_json::json!(2))),
                    ]),
                    expected: BTreeMap::from([(
                        "port-result-in".to_string(),
                        sample(serde_json::json!(5)),
                    )]),
                    must_pass: true,
                    must_fail_at_tick: None,
                },
                TestVector {
                    id: "tv-wrong-expected".to_string(),
                    description: concat!(
                        "Wrong expectation: expected 1 (from reassociated (a - b) - c) ",
                        "must be reported as FAIL at tick 0"
                    )
                    .to_string(),
                    inputs: BTreeMap::from([
                        ("port-a-out".to_string(), sample(serde_json::json!(10))),
                        ("port-b-out".to_string(), sample(serde_json::json!(7))),
                        ("port-c-out".to_string(), sample(serde_json::json!(2))),
                    ]),
                    expected: BTreeMap::from([(
                        "port-result-in".to_string(),
                        sample(serde_json::json!(1)),
                    )]),
                    must_pass: false,
                    must_fail_at_tick: Some(TickCount::from_u64(0)),
                },
            ],
            expected_result: 5,
            wrong_result_from_reassociation: 1,
        }
    }

    // -----------------------------------------------------------------------
    // Round-trip tests
    // -----------------------------------------------------------------------

    #[test]
    fn schema_f01_roundtrip_via_json() {
        let fixture = make_f01_fixture();
        let json = serde_json::to_string(&fixture).expect("serialize");
        let restored: F01FixtureDocument = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(fixture, restored);
    }

    #[test]
    fn schema_f01_canonical_json_sorted_keys() {
        let fixture = make_f01_fixture();
        let json = canonical_json_string(&fixture).expect("canonical serialization");
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        verify_canonical(&parsed).expect("keys are sorted");
    }

    #[test]
    fn schema_f01_canonical_idempotent() {
        // Applying canonicalize twice must yield the same result.
        let fixture = make_f01_fixture();
        let v: serde_json::Value = serde_json::to_value(&fixture).unwrap();
        let once = canonicalize(v.clone());
        let twice = canonicalize(once.clone());
        assert_eq!(once, twice);
    }

    #[test]
    fn schema_f01_stable_ids_consistent() {
        // All connection endpoint IDs must reference ports that exist in the model.
        let fixture = make_f01_fixture();
        let port_ids: std::collections::HashSet<_> = fixture
            .model
            .blocks
            .iter()
            .flat_map(|b| b.ports.iter().map(|p| p.id.clone()))
            .collect();
        for conn in &fixture.model.connections {
            assert!(
                port_ids.contains(&conn.from_port),
                "from_port '{}' in conn '{}' not found",
                conn.from_port,
                conn.id
            );
            assert!(
                port_ids.contains(&conn.to_port),
                "to_port '{}' in conn '{}' not found",
                conn.to_port,
                conn.id
            );
        }
    }

    #[test]
    fn schema_f01_expected_result_is_5() {
        // Independent arithmetic check: a - (b - c) = 10 - (7 - 2) = 5.
        let a: i16 = 10;
        let b: i16 = 7;
        let c: i16 = 2;
        let correct = a - (b - c);
        let wrong = (a - b) - c; // what reassociation would give
        assert_eq!(correct, 5, "a - (b - c) must be 5");
        assert_eq!(wrong, 1, "reassociated (a - b) - c must be 1");
        assert_ne!(correct, wrong, "results must differ to prove non-reassociation");
    }

    #[test]
    fn schema_f01_fixture_json_parses() {
        // The fixture JSON file must deserialize cleanly into F01FixtureDocument.
        let parsed: F01FixtureDocument =
            serde_json::from_str(F01_JSON).expect("F01 fixture JSON must parse");
        assert_eq!(parsed.fixture_id, "f01-real-c-pipeline");
        assert_eq!(parsed.expected_result, 5);
        assert_eq!(parsed.wrong_result_from_reassociation, 1);
        assert_eq!(parsed.manifest.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn schema_f01_fixture_json_matches_builder() {
        // The JSON fixture file must round-trip to the same value as the Rust builder.
        let from_json: F01FixtureDocument =
            serde_json::from_str(F01_JSON).expect("parse");
        let from_code = make_f01_fixture();

        // Serialize both to canonical JSON for comparison (avoids serde_json::Value
        // ordering issues with parameters: {}).
        let json_a = canonical_json_string(&from_json).expect("canonical A");
        let json_b = canonical_json_string(&from_code).expect("canonical B");
        assert_eq!(json_a, json_b, "JSON fixture must match the Rust builder");
    }

    // -----------------------------------------------------------------------
    // Fingerprint round-trip
    // -----------------------------------------------------------------------

    #[test]
    fn schema_build_fingerprint_roundtrip() {
        let fp = BuildFingerprint::stub();
        let json = serde_json::to_string(&fp).expect("serialize");
        let restored: BuildFingerprint = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(fp, restored);
    }

    #[test]
    fn schema_run_fingerprint_roundtrip() {
        let fp = RunFingerprint::stub(RunBackend::Mil);
        let json = serde_json::to_string(&fp).expect("serialize");
        let restored: RunFingerprint = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(fp, restored);
    }

    #[test]
    fn schema_semantic_digest_placeholder_len() {
        let d = SemanticDigest::placeholder();
        assert_eq!(d.algorithm, "sha256");
        assert_eq!(d.hex.len(), 64, "SHA-256 hex must be 64 chars");
    }

    // -----------------------------------------------------------------------
    // TickCount
    // -----------------------------------------------------------------------

    #[test]
    fn schema_tick_count_roundtrip() {
        let t = TickCount::from_u64(100_000);
        assert_eq!(t.to_u64().unwrap(), 100_000);
        let json = serde_json::to_string(&t).unwrap();
        // Must be a JSON string, not a number (BigInt-safe).
        assert!(json.starts_with('"'), "TickCount must serialize as JSON string");
        let restored: TickCount = serde_json::from_str(&json).unwrap();
        assert_eq!(t, restored);
    }

    #[test]
    fn schema_tick_count_max_u64_safe() {
        let max = TickCount::from_u64(u64::MAX);
        let json = serde_json::to_string(&max).unwrap();
        let restored: TickCount = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.to_u64().unwrap(), u64::MAX);
    }
}
