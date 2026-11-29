//! Canonical JSON serialization helpers for Aaron project documents.
//!
//! Canonical form:
//! - Object keys sorted lexicographically (UTF-8 byte order).
//! - Array element order preserved (arrays are ordered data).
//! - No trailing whitespace.
//! - All numbers use compact decimal representation.
//!
//! Tick counters and scale/bias coefficients are stored as JSON strings, not
//! numbers, so they are unaffected by floating-point serialization.

use serde::Serialize;

/// Recursively sort all JSON object keys. Array element order is preserved.
pub fn canonicalize(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut sorted = serde_json::Map::new();
            let mut keys: Vec<String> = map.keys().cloned().collect();
            keys.sort(); // UTF-8 lexicographic
            for key in keys {
                let v = map.get(&key).unwrap().clone();
                sorted.insert(key, canonicalize(v));
            }
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.into_iter().map(canonicalize).collect())
        }
        other => other, // scalars are already canonical
    }
}

/// Serialize `value` to compact canonical JSON (sorted keys).
pub fn canonical_json_string<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let raw = serde_json::to_value(value)?;
    let canonical = canonicalize(raw);
    serde_json::to_string(&canonical)
}

/// Serialize `value` to pretty-printed canonical JSON (sorted keys, 2-space indent).
pub fn canonical_json_pretty<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let raw = serde_json::to_value(value)?;
    let canonical = canonicalize(raw);
    serde_json::to_string_pretty(&canonical)
}

/// Verify that a JSON value already has sorted object keys at every level.
/// Returns `Ok(())` if canonical, `Err(description)` otherwise.
pub fn verify_canonical(value: &serde_json::Value) -> Result<(), String> {
    match value {
        serde_json::Value::Object(map) => {
            let keys: Vec<&String> = map.keys().collect();
            for i in 1..keys.len() {
                if keys[i - 1] > keys[i] {
                    return Err(format!(
                        "unsorted object keys: {:?} > {:?}",
                        keys[i - 1],
                        keys[i]
                    ));
                }
            }
            for v in map.values() {
                verify_canonical(v)?;
            }
            Ok(())
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                verify_canonical(v)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
