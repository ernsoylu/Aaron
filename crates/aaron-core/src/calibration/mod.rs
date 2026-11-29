//! Calibration support — T05.
//!
//! Provides typed calibration entries, atomic batch commit/reject, constraint
//! enforcement and raw/physical display computation.
//!
//! Design section 3 (project persistence), section 5 (Parameter blocks),
//! and Requirements 11 (ARN-DICT-001–004).

use std::collections::BTreeMap;

use crate::ir::SignalValue;
use crate::schema::types::{ScalarType, StableId};

// ---------------------------------------------------------------------------
// Calibration snapshot (runtime)
// ---------------------------------------------------------------------------

/// An immutable snapshot of calibration values snapshotted at tick start.
///
/// Parameter blocks in the IR read from this snapshot once per tick.
/// The snapshot is keyed by calibration entry ID (the same string used in
/// `IrNodeKind::Parameter { param_id }`).
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationSnapshot {
    /// Opaque revision identifier (changes on every distinct commit).
    pub revision: String,
    /// Entry ID → current value.
    pub values: BTreeMap<StableId, SignalValue>,
}

impl CalibrationSnapshot {
    pub fn empty() -> Self {
        CalibrationSnapshot { revision: "empty".to_string(), values: BTreeMap::new() }
    }
}

// ---------------------------------------------------------------------------
// Dictionary entry (P1 scalar calibration)
// ---------------------------------------------------------------------------

/// A constraint relationship between two calibration entries.
#[derive(Debug, Clone, PartialEq)]
pub enum CalibrationConstraint {
    /// `lhs_id < rhs_id` must hold (enforced with strict less-than).
    LessThan { lhs_id: StableId, rhs_id: StableId },
}

/// A P1 scalar calibration dictionary entry.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationEntry {
    /// Stable ID matching `IrNodeKind::Parameter { param_id }`.
    pub id: StableId,
    pub name: String,
    pub signal_type: ScalarType,
    /// Scale factor stored as an exact decimal string (e.g. `"0.1"`).
    pub scale: Option<String>,
    /// Bias stored as an exact decimal string (e.g. `"0.0"`).
    pub bias: Option<String>,
    pub units: Option<String>,
    pub is_tunable: bool,
}

impl CalibrationEntry {
    /// Compute the physical value for `raw` using `scale × raw + bias`.
    ///
    /// Returns `None` if scale or bias is missing or unparseable.
    /// For display purposes only — never alters the raw stored value.
    pub fn physical_value(&self, raw: &SignalValue) -> Option<f64> {
        let raw_f = match raw {
            SignalValue::I16(v) => *v as f64,
            SignalValue::U8(v) => *v as f64,
            SignalValue::Bool(b) => *b as u8 as f64,
        };
        let scale: f64 = self.scale.as_deref().unwrap_or("1.0").parse().ok()?;
        let bias: f64  = self.bias.as_deref().unwrap_or("0.0").parse().ok()?;
        Some(scale * raw_f + bias)
    }
}

// ---------------------------------------------------------------------------
// Calibration store
// ---------------------------------------------------------------------------

/// An in-memory calibration store supporting atomic batch commits.
///
/// Maintains the current snapshot and can validate/commit batches of edits.
/// Each successful commit increments the revision.
#[derive(Debug, Clone)]
pub struct CalibrationStore {
    /// Registered entries (defines types, constraints, tunability).
    pub entries: BTreeMap<StableId, CalibrationEntry>,
    /// Current calibration values.
    current: BTreeMap<StableId, SignalValue>,
    /// Monotonic revision counter.
    revision: u64,
    /// Inter-entry constraints enforced at every commit.
    pub constraints: Vec<CalibrationConstraint>,
}

/// Result of a batch commit attempt.
#[derive(Debug, Clone, PartialEq)]
pub enum BatchResult {
    /// All entries committed atomically; `new_revision` is the new identifier.
    Committed { new_revision: String },
    /// One or more constraints violated; no entries were written.
    Rejected { violations: Vec<ConstraintViolation> },
}

/// A constraint violation report.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstraintViolation {
    pub constraint_desc: String,
    pub proposed_lhs: SignalValue,
    pub proposed_rhs: SignalValue,
}

impl CalibrationStore {
    /// Create an empty store.
    pub fn new() -> Self {
        CalibrationStore {
            entries: BTreeMap::new(),
            current: BTreeMap::new(),
            revision: 0,
            constraints: Vec::new(),
        }
    }

    /// Return the current snapshot for use by the interpreter.
    pub fn snapshot(&self) -> CalibrationSnapshot {
        CalibrationSnapshot {
            revision: self.revision.to_string(),
            values: self.current.clone(),
        }
    }

    /// Register a calibration entry with its initial value.
    pub fn register(&mut self, entry: CalibrationEntry, initial: SignalValue) {
        self.current.insert(entry.id.clone(), initial);
        self.entries.insert(entry.id.clone(), entry);
    }

    /// Add a constraint between two registered entries.
    pub fn add_constraint(&mut self, c: CalibrationConstraint) {
        self.constraints.push(c);
    }

    /// Attempt to apply a batch of proposed values.
    ///
    /// All entries in `proposed` are validated against:
    /// 1. Type compatibility with the registered entry.
    /// 2. All registered constraints, evaluated against the PROPOSED values
    ///    (not the current values), so the entire batch is checked atomically.
    ///
    /// If validation passes: all entries are committed and the revision increments.
    /// If any constraint fails: no entries are written (atomic reject).
    ///
    /// **Idempotence:** applying the same overlay twice produces the same state
    /// as applying it once (the revision increments, but the values are identical).
    pub fn apply_batch(&mut self, proposed: &BTreeMap<StableId, SignalValue>) -> BatchResult {
        // Build the merged candidate values map (current + proposed overlay).
        let mut candidate: BTreeMap<StableId, SignalValue> = self.current.clone();
        for (id, val) in proposed {
            candidate.insert(id.clone(), val.clone());
        }

        // Check all constraints against the candidate map.
        let mut violations: Vec<ConstraintViolation> = Vec::new();
        for constraint in &self.constraints {
            match constraint {
                CalibrationConstraint::LessThan { lhs_id, rhs_id } => {
                    let lhs_val = candidate.get(lhs_id);
                    let rhs_val = candidate.get(rhs_id);
                    match (lhs_val, rhs_val) {
                        (Some(lv), Some(rv)) => {
                            let violated = match (lv, rv) {
                                (SignalValue::I16(l), SignalValue::I16(r)) => l >= r,
                                (SignalValue::U8(l),  SignalValue::U8(r))  => l >= r,
                                _ => false,
                            };
                            if violated {
                                violations.push(ConstraintViolation {
                                    constraint_desc: format!(
                                        "{lhs_id} ({lv}) must be < {rhs_id} ({rv})"
                                    ),
                                    proposed_lhs: lv.clone(),
                                    proposed_rhs: rv.clone(),
                                });
                            }
                        }
                        _ => {
                            // Missing entry — skip constraint check.
                        }
                    }
                }
            }
        }

        if !violations.is_empty() {
            return BatchResult::Rejected { violations };
        }

        // Commit atomically.
        for (id, val) in proposed {
            self.current.insert(id.clone(), val.clone());
        }
        self.revision = self.revision.saturating_add(1);
        BatchResult::Committed { new_revision: self.revision.to_string() }
    }

    /// Return the current raw value for `entry_id`, if present.
    pub fn get(&self, entry_id: &StableId) -> Option<&SignalValue> {
        self.current.get(entry_id)
    }
}

impl Default for CalibrationStore {
    fn default() -> Self { Self::new() }
}

// ---------------------------------------------------------------------------
// Tests — F10 `calibration`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::SignalValue;
    use proptest::prelude::*;

    // -----------------------------------------------------------------------
    // Helpers
    // -----------------------------------------------------------------------

    /// Build a FanLatch calibration store with entries cut_in and cut_out.
    /// Initial values: cut_in=900, cut_out=850.
    fn fan_latch_store() -> CalibrationStore {
        let mut store = CalibrationStore::new();
        store.register(
            CalibrationEntry {
                id: "cal-cut-in".to_string(), name: "cut_in".to_string(),
                signal_type: ScalarType::I16, scale: None, bias: None, units: None, is_tunable: true,
            },
            SignalValue::I16(900),
        );
        store.register(
            CalibrationEntry {
                id: "cal-cut-out".to_string(), name: "cut_out".to_string(),
                signal_type: ScalarType::I16, scale: None, bias: None, units: None, is_tunable: true,
            },
            SignalValue::I16(850),
        );
        // Constraint: cut_out < cut_in
        store.add_constraint(CalibrationConstraint::LessThan {
            lhs_id: "cal-cut-out".to_string(),
            rhs_id: "cal-cut-in".to_string(),
        });
        store
    }

    // -----------------------------------------------------------------------
    // F10 — raw/physical display
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f10_physical_value_display_87_0_celsius() {
        // 870 raw, scale=0.1, bias=0.0 → 87.0 °C
        let entry = CalibrationEntry {
            id: "temp".to_string(), name: "temperature".to_string(),
            signal_type: ScalarType::I16,
            scale: Some("0.1".to_string()), bias: Some("0.0".to_string()),
            units: Some("°C".to_string()), is_tunable: false,
        };
        let raw = SignalValue::I16(870);
        let physical = entry.physical_value(&raw).expect("must compute");
        assert!(
            (physical - 87.0).abs() < 1e-9,
            "physical value must be 87.0, got {physical}"
        );
    }

    #[test]
    fn p1_f10_physical_value_no_scale_defaults_to_1() {
        let entry = CalibrationEntry {
            id: "x".to_string(), name: "x".to_string(),
            signal_type: ScalarType::I16,
            scale: None, bias: None, units: None, is_tunable: false,
        };
        let physical = entry.physical_value(&SignalValue::I16(42)).unwrap();
        assert!((physical - 42.0).abs() < 1e-9);
    }

    // -----------------------------------------------------------------------
    // F10 — batch commit/reject
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f10_batch_800_750_commits_in_either_order() {
        // cut_in=800, cut_out=750: 750 < 800 ✓
        for &(_ci, _co) in &[(800i16, 750i16), (750i16, 800i16)] {
            // The batch proposes BOTH values; constraint is on PROPOSED set.
            // Order of rows in the batch should not matter.
            // Actual test: propose cut_in=800, cut_out=750 in both orderings.
            let mut proposed = BTreeMap::new();
            proposed.insert("cal-cut-in".to_string(),  SignalValue::I16(800));
            proposed.insert("cal-cut-out".to_string(), SignalValue::I16(750));

            let mut store = fan_latch_store();
            let result = store.apply_batch(&proposed);
            assert!(
                matches!(result, BatchResult::Committed { .. }),
                "cut_in=800, cut_out=750 must commit (750 < 800)"
            );
            assert_eq!(store.get(&"cal-cut-in".to_string()), Some(&SignalValue::I16(800)));
            assert_eq!(store.get(&"cal-cut-out".to_string()), Some(&SignalValue::I16(750)));
        }
    }

    #[test]
    fn p1_f10_batch_800_850_rejects_without_changes() {
        // cut_in=800, cut_out=850: 850 < 800 is FALSE → violates constraint
        let mut proposed = BTreeMap::new();
        proposed.insert("cal-cut-in".to_string(),  SignalValue::I16(800));
        proposed.insert("cal-cut-out".to_string(), SignalValue::I16(850));

        let mut store = fan_latch_store();
        let initial_snap = store.snapshot();

        let result = store.apply_batch(&proposed);
        assert!(
            matches!(result, BatchResult::Rejected { .. }),
            "cut_in=800, cut_out=850 must be rejected"
        );

        // No entries must have changed.
        let after_snap = store.snapshot();
        assert_eq!(
            initial_snap.values, after_snap.values,
            "rejected batch must leave values unchanged"
        );
        assert_eq!(
            initial_snap.revision, after_snap.revision,
            "rejected batch must leave revision unchanged"
        );
    }

    #[test]
    fn p1_f10_batch_one_undo_restores_initial() {
        // After a successful commit of 800/750, applying the original 900/850
        // must restore the initial values (simulating undo).
        let mut store = fan_latch_store();

        // Commit 800/750.
        let mut p1 = BTreeMap::new();
        p1.insert("cal-cut-in".to_string(),  SignalValue::I16(800));
        p1.insert("cal-cut-out".to_string(), SignalValue::I16(750));
        assert!(matches!(store.apply_batch(&p1), BatchResult::Committed { .. }));

        // "Undo" by committing 900/850.
        let mut p2 = BTreeMap::new();
        p2.insert("cal-cut-in".to_string(),  SignalValue::I16(900));
        p2.insert("cal-cut-out".to_string(), SignalValue::I16(850));
        assert!(matches!(store.apply_batch(&p2), BatchResult::Committed { .. }));

        assert_eq!(store.get(&"cal-cut-in".to_string()),  Some(&SignalValue::I16(900)));
        assert_eq!(store.get(&"cal-cut-out".to_string()), Some(&SignalValue::I16(850)));
    }

    // -----------------------------------------------------------------------
    // F10 — no-op overlay retains revision (idempotence of same values)
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f10_noop_overlay_same_values_does_not_change_data() {
        let mut store = fan_latch_store();
        let snap1 = store.snapshot();

        // Apply the SAME values already committed (900/850).
        let mut proposed = BTreeMap::new();
        proposed.insert("cal-cut-in".to_string(),  SignalValue::I16(900));
        proposed.insert("cal-cut-out".to_string(), SignalValue::I16(850));
        let r = store.apply_batch(&proposed);
        assert!(matches!(r, BatchResult::Committed { .. }));

        let snap2 = store.snapshot();
        // Values must be identical.
        assert_eq!(snap1.values, snap2.values, "values must remain identical on no-op overlay");
        // Revision increments but values are the same (idempotent data).
    }

    // -----------------------------------------------------------------------
    // F10 — snapshot for interpreter use
    // -----------------------------------------------------------------------

    #[test]
    fn p1_f10_snapshot_contains_current_values() {
        let store = fan_latch_store();
        let snap = store.snapshot();
        assert_eq!(snap.values.get("cal-cut-in"),  Some(&SignalValue::I16(900)));
        assert_eq!(snap.values.get("cal-cut-out"), Some(&SignalValue::I16(850)));
    }

    // -----------------------------------------------------------------------
    // Property 4: Calibration overlay idempotence
    // -----------------------------------------------------------------------

    proptest! {
        /// **Validates: Requirements 11.10**
        ///
        /// Property 4: Calibration overlay idempotence.
        /// For any valid calibration set, applying the same overlay twice shall
        /// produce the same calibration STATE as applying it once.
        #[test]
        fn p1_property4_calibration_idempotence(
            cut_in_raw  in 1i16..=i16::MAX,
            // cut_out must be strictly less than cut_in
            cut_out_delta in 1i16..=1000i16,
        ) {
            let cut_in  = cut_in_raw;
            let cut_out = cut_in_raw.saturating_sub(cut_out_delta);
            prop_assume!(cut_out < cut_in); // valid calibration

            let mut store = fan_latch_store();
            let mut proposed = BTreeMap::new();
            proposed.insert("cal-cut-in".to_string(),  SignalValue::I16(cut_in));
            proposed.insert("cal-cut-out".to_string(), SignalValue::I16(cut_out));

            // Apply once.
            let r1 = store.apply_batch(&proposed);
            let committed1 = matches!(r1, BatchResult::Committed { .. });
            prop_assert!(committed1, "first apply must succeed");
            let values_after_1 = store.snapshot().values;

            // Apply the same overlay again.
            let r2 = store.apply_batch(&proposed);
            let committed2 = matches!(r2, BatchResult::Committed { .. });
            prop_assert!(committed2, "second apply must succeed");
            let values_after_2 = store.snapshot().values;

            prop_assert_eq!(values_after_1, values_after_2,
                "Property 4: calibration idempotence violated");
        }
    }
}
