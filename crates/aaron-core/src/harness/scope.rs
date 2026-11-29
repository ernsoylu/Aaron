//! T08 — Scope chunk transport.
//!
//! Bounded scope chunks with backpressure for signal recording.
//!
//! Design section 7: "Scope chunks contain: run/revision, signal/type ID,
//! sequence, starting tick or explicit ticks, sample-hit flags and native
//! typed values. Encode Boolean transport as canonical bytes 0/1. Transfer
//! ownership of bounded ArrayBuffers."
//!
//! Budgets (design section 8):
//! - Maximum queued transferable data: 4 MiB.
//! - Chunk maximum: 64 KiB, with smaller final chunks.
//!
//! Satisfies: ARN-SCOPE-002.

use crate::ir::SignalValue;
use crate::schema::types::StableId;

/// Maximum scope chunk size in bytes (64 KiB).
pub const SCOPE_CHUNK_MAX_BYTES: usize = 64 * 1024;

/// Maximum queued transferable data (4 MiB).
pub const SCOPE_QUEUE_MAX_BYTES: usize = 4 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Signal kind
// ---------------------------------------------------------------------------

/// The native kind of a scope signal (drives encoding and size calculation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalKind {
    /// Boolean, encoded as canonical bytes 0 or 1 (not raw Rust bool repr).
    Bool,
    /// Signed 16-bit integer.
    I16,
    /// Unsigned 8-bit integer.
    U8,
}

impl SignalKind {
    /// Return the wire bytes per sample: `sizeof(u64 tick) + sizeof(value)`.
    pub fn bytes_per_sample(self) -> usize {
        match self {
            SignalKind::Bool => 8 + 1, // 9 bytes
            SignalKind::I16  => 8 + 2, // 10 bytes
            SignalKind::U8   => 8 + 1, // 9 bytes
        }
    }

    /// Maximum number of samples per 64 KiB chunk.
    pub fn max_samples_per_64k_chunk(self) -> usize {
        SCOPE_CHUNK_MAX_BYTES / self.bytes_per_sample()
    }

    /// Derive `SignalKind` from a sample value.
    pub fn from_signal_value(v: &SignalValue) -> Self {
        match v {
            SignalValue::Bool(_) => SignalKind::Bool,
            SignalValue::I16(_)  => SignalKind::I16,
            SignalValue::U8(_)   => SignalKind::U8,
        }
    }
}

// ---------------------------------------------------------------------------
// Chunk metadata
// ---------------------------------------------------------------------------

/// Metadata for a scope chunk.
///
/// Carried by every chunk so the UI can reconstruct the signal independently
/// of delivery ordering (though out-of-order detection is an error).
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeChunkMeta {
    /// Run revision from the CalibrationSnapshot or run identity.
    pub run_revision: String,
    /// Signal identifier (stable port ID or probe ID).
    pub signal_id: StableId,
    /// Chunk sequence number within this signal's run (0-based, monotonic).
    pub sequence: u64,
    /// Tick index of the first sample in this chunk.
    pub start_tick: u64,
    /// Native signal type, for correct decoding on the UI side.
    pub signal_kind: SignalKind,
}

// ---------------------------------------------------------------------------
// Scope chunk
// ---------------------------------------------------------------------------

/// A bounded scope chunk carrying typed signal samples.
///
/// Samples are `(tick_index, value)` pairs. Within a chunk, tick indices are
/// consecutive with no gaps. Chunks are produced in ascending sequence order.
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeChunk {
    pub meta: ScopeChunkMeta,
    /// Samples in this chunk: `(tick, value)`.
    pub samples: Vec<(u64, SignalValue)>,
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors that can occur during scope chunk operations.
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeError {
    /// A chunk arrived with an unexpected sequence number.
    OutOfSequence { expected: u64, got: u64 },
    /// A tick index appeared twice (duplicate sample).
    DuplicateTick { tick: u64 },
    /// A tick index was skipped (gap between consecutive chunks or within a chunk).
    GapDetected { from_tick: u64, to_tick: u64 },
    /// Signal kind changed between chunks of the same signal.
    TypeMismatch { expected: SignalKind, got: SignalKind },
    /// Signal ID changed between chunks.
    SignalIdMismatch { expected: String, got: String },
}

// ---------------------------------------------------------------------------
// Producer: chunk a signal into bounded chunks
// ---------------------------------------------------------------------------

/// Chunk a sequence of `(tick, value)` samples into bounded `ScopeChunk`s.
///
/// The `max_samples_per_chunk` parameter allows callers to test with smaller
/// chunk sizes than the production 64 KiB limit. For production use, pass
/// `SignalKind::from_signal_value(&samples[0].1).max_samples_per_64k_chunk()`.
///
/// Chunks carry run_revision, signal_id, sequence numbers and start_tick so
/// the receiver can reconstruct the signal without side-channel state.
pub fn chunk_signal(
    signal_id: &str,
    run_revision: &str,
    samples: &[(u64, SignalValue)],
    max_samples_per_chunk: usize,
) -> Vec<ScopeChunk> {
    if samples.is_empty() || max_samples_per_chunk == 0 {
        return vec![];
    }

    let kind = SignalKind::from_signal_value(&samples[0].1);
    let mut chunks = Vec::new();
    let mut sequence: u64 = 0;

    for window in samples.chunks(max_samples_per_chunk) {
        let start_tick = window[0].0;
        chunks.push(ScopeChunk {
            meta: ScopeChunkMeta {
                run_revision: run_revision.to_string(),
                signal_id: signal_id.to_string(),
                sequence,
                start_tick,
                signal_kind: kind,
            },
            samples: window.to_vec(),
        });
        sequence += 1;
    }

    chunks
}

// ---------------------------------------------------------------------------
// Consumer: reconstruct signal from chunks
// ---------------------------------------------------------------------------

/// Reconstruct a signal from an ordered sequence of chunks.
///
/// Verifies:
/// 1. Chunks arrive in monotonically increasing sequence order.
/// 2. All chunks share the same `signal_kind` (no type mutation mid-signal).
/// 3. All chunks share the same `signal_id`.
/// 4. No duplicate tick indices within or across chunks.
/// 5. No tick index gaps (all ticks `start..=end` are present).
pub fn reconstruct_signal(chunks: &[ScopeChunk]) -> Result<Vec<(u64, SignalValue)>, ScopeError> {
    if chunks.is_empty() {
        return Ok(vec![]);
    }

    let expected_kind = chunks[0].meta.signal_kind;
    let expected_id = &chunks[0].meta.signal_id;
    let mut result: Vec<(u64, SignalValue)> = Vec::new();
    let mut expected_sequence: u64 = 0;
    let mut last_tick: Option<u64> = None;

    for chunk in chunks {
        // Sequence order check.
        if chunk.meta.sequence != expected_sequence {
            return Err(ScopeError::OutOfSequence {
                expected: expected_sequence,
                got: chunk.meta.sequence,
            });
        }
        expected_sequence += 1;

        // Type consistency check.
        if chunk.meta.signal_kind != expected_kind {
            return Err(ScopeError::TypeMismatch {
                expected: expected_kind,
                got: chunk.meta.signal_kind,
            });
        }

        // Signal ID consistency check.
        if &chunk.meta.signal_id != expected_id {
            return Err(ScopeError::SignalIdMismatch {
                expected: expected_id.clone(),
                got: chunk.meta.signal_id.clone(),
            });
        }

        for &(tick, ref value) in &chunk.samples {
            if let Some(prev) = last_tick {
                if tick == prev {
                    return Err(ScopeError::DuplicateTick { tick });
                }
                if tick != prev + 1 {
                    return Err(ScopeError::GapDetected {
                        from_tick: prev,
                        to_tick: tick,
                    });
                }
            }
            last_tick = Some(tick);
            result.push((tick, value.clone()));
        }
    }

    Ok(result)
}

// ---------------------------------------------------------------------------
// Transition counting
// ---------------------------------------------------------------------------

/// Count rising (false→true) and falling (true→false) transitions in a
/// Boolean signal.
///
/// Design section 7 (F14): "no transition counted before tick zero."
/// A transition is a change from one sample to the adjacent next sample.
/// Returns `(rising_count, falling_count)`.
pub fn count_bool_transitions(samples: &[(u64, SignalValue)]) -> (usize, usize) {
    let mut rising = 0usize;
    let mut falling = 0usize;

    for window in samples.windows(2) {
        let prev = window[0].1.as_bool();
        let curr = window[1].1.as_bool();
        match (prev, curr) {
            (false, true) => rising += 1,
            (true, false) => falling += 1,
            _ => {}
        }
    }

    (rising, falling)
}

// ---------------------------------------------------------------------------
// Tests — F14 `scope-chunks` (covered by `cargo test -p aaron-core harness`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::SignalValue;

    /// Generate the F14 signal: `(tick mod 32) < 16` for `tick_count` ticks.
    fn gen_f14(tick_count: u64) -> Vec<(u64, SignalValue)> {
        (0..tick_count)
            .map(|tick| (tick, SignalValue::Bool((tick % 32) < 16)))
            .collect()
    }

    // -----------------------------------------------------------------------
    // F14 — signal correctness
    // -----------------------------------------------------------------------

    #[test]
    fn scope_f14_10000_ticks_total_samples() {
        let s = gen_f14(10_000);
        assert_eq!(s.len(), 10_000);
    }

    #[test]
    fn scope_f14_first_16_ticks_true_next_16_false() {
        let s = gen_f14(32);
        for &(tick, ref val) in &s[0..16] {
            assert_eq!(*val, SignalValue::Bool(true), "tick {tick} must be true");
        }
        for &(tick, ref val) in &s[16..32] {
            assert_eq!(*val, SignalValue::Bool(false), "tick {tick} must be false");
        }
    }

    #[test]
    fn scope_f14_624_transitions_312_rising_312_falling() {
        let s = gen_f14(10_000);
        let (rising, falling) = count_bool_transitions(&s);
        assert_eq!(rising, 312, "must have 312 rising transitions");
        assert_eq!(falling, 312, "must have 312 falling transitions");
        assert_eq!(rising + falling, 624, "total transitions must be 624");
    }

    // -----------------------------------------------------------------------
    // F14 — chunk size 16
    // -----------------------------------------------------------------------

    #[test]
    fn scope_f14_chunk16_correct_chunk_count() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        // ceil(10000 / 16) = 625
        assert_eq!(chunks.len(), 625);
    }

    #[test]
    fn scope_f14_chunk16_sequence_numbers() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        for (i, c) in chunks.iter().enumerate() {
            assert_eq!(c.meta.sequence, i as u64, "sequence must equal index");
        }
    }

    #[test]
    fn scope_f14_chunk16_start_ticks() {
        let s = gen_f14(100);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        // start_tick of chunk i = i * 16
        for (i, c) in chunks.iter().enumerate() {
            assert_eq!(
                c.meta.start_tick,
                (i * 16) as u64,
                "chunk {i} start_tick must be {}",
                i * 16
            );
        }
    }

    #[test]
    fn scope_f14_chunk16_reconstructs_correctly() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        let r = reconstruct_signal(&chunks).expect("reconstruction must succeed");
        assert_eq!(r.len(), 10_000);
        assert_eq!(r, s, "reconstructed signal must match original");
    }

    // -----------------------------------------------------------------------
    // F14 — chunk size 19
    // -----------------------------------------------------------------------

    #[test]
    fn scope_f14_chunk19_correct_chunk_count() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 19);
        // ceil(10000 / 19) = 527
        let expected = (10_000 + 18) / 19;
        assert_eq!(chunks.len(), expected, "must have {expected} chunks");
    }

    #[test]
    fn scope_f14_chunk19_reconstructs_correctly() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 19);
        let r = reconstruct_signal(&chunks).expect("reconstruction must succeed");
        assert_eq!(r.len(), 10_000);
        assert_eq!(r, s, "reconstructed signal must match original");
    }

    // -----------------------------------------------------------------------
    // F14 — chunk 16 and 19 produce same signal
    // -----------------------------------------------------------------------

    #[test]
    fn scope_f14_chunk16_and_19_produce_same_signal() {
        let s = gen_f14(10_000);
        let c16 = chunk_signal("probe-f14", "rev-1", &s, 16);
        let c19 = chunk_signal("probe-f14", "rev-1", &s, 19);
        let r16 = reconstruct_signal(&c16).expect("chunk16 must reconstruct");
        let r19 = reconstruct_signal(&c19).expect("chunk19 must reconstruct");
        assert_eq!(r16, r19, "chunks of size 16 and 19 must produce identical signals");
    }

    // -----------------------------------------------------------------------
    // F14 — transitions preserved after chunking
    // -----------------------------------------------------------------------

    #[test]
    fn scope_f14_transitions_preserved_chunk16() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        let r = reconstruct_signal(&chunks).unwrap();
        let (rising, falling) = count_bool_transitions(&r);
        assert_eq!(rising, 312, "rising transitions must be 312 after chunk-16");
        assert_eq!(falling, 312, "falling transitions must be 312 after chunk-16");
    }

    #[test]
    fn scope_f14_transitions_preserved_chunk19() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 19);
        let r = reconstruct_signal(&chunks).unwrap();
        let (rising, falling) = count_bool_transitions(&r);
        assert_eq!(rising, 312, "rising transitions must be 312 after chunk-19");
        assert_eq!(falling, 312, "falling transitions must be 312 after chunk-19");
    }

    // -----------------------------------------------------------------------
    // F14 — no duplicates, no gaps
    // -----------------------------------------------------------------------

    #[test]
    fn scope_f14_chunk16_no_duplicates_no_gaps() {
        let s = gen_f14(10_000);
        let chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        let r = reconstruct_signal(&chunks)
            .expect("no duplicates or gaps expected");
        for (i, &(tick, _)) in r.iter().enumerate() {
            assert_eq!(tick, i as u64, "tick at position {i} must equal {i}");
        }
    }

    // -----------------------------------------------------------------------
    // Error detection
    // -----------------------------------------------------------------------

    #[test]
    fn scope_error_out_of_sequence_detected() {
        let s = gen_f14(32);
        let mut chunks = chunk_signal("probe-f14", "rev-1", &s, 16);
        // Swap to create out-of-order delivery.
        chunks.swap(0, 1);
        let result = reconstruct_signal(&chunks);
        assert!(
            matches!(result, Err(ScopeError::OutOfSequence { .. })),
            "swapped chunks must produce OutOfSequence error"
        );
    }

    #[test]
    fn scope_error_duplicate_tick_detected() {
        // Build two chunks that share a tick.
        let samples_a = vec![
            (0u64, SignalValue::Bool(true)),
            (1u64, SignalValue::Bool(false)),
        ];
        let samples_b = vec![
            (1u64, SignalValue::Bool(false)), // duplicate tick 1
            (2u64, SignalValue::Bool(true)),
        ];
        let chunks = vec![
            ScopeChunk {
                meta: ScopeChunkMeta {
                    run_revision: "r".to_string(),
                    signal_id: "s".to_string(),
                    sequence: 0,
                    start_tick: 0,
                    signal_kind: SignalKind::Bool,
                },
                samples: samples_a,
            },
            ScopeChunk {
                meta: ScopeChunkMeta {
                    run_revision: "r".to_string(),
                    signal_id: "s".to_string(),
                    sequence: 1,
                    start_tick: 1,
                    signal_kind: SignalKind::Bool,
                },
                samples: samples_b,
            },
        ];
        let result = reconstruct_signal(&chunks);
        assert!(
            matches!(result, Err(ScopeError::DuplicateTick { tick: 1 })),
            "duplicate tick must produce DuplicateTick error"
        );
    }

    // -----------------------------------------------------------------------
    // Metadata
    // -----------------------------------------------------------------------

    #[test]
    fn scope_run_revision_in_all_chunks() {
        let s = gen_f14(100);
        let chunks = chunk_signal("p", "my-rev", &s, 20);
        for c in &chunks {
            assert_eq!(c.meta.run_revision, "my-rev");
        }
    }

    #[test]
    fn scope_signal_kind_is_bool_for_boolean_signal() {
        let s = gen_f14(10);
        let chunks = chunk_signal("p", "r", &s, 5);
        for c in &chunks {
            assert_eq!(c.meta.signal_kind, SignalKind::Bool);
        }
    }

    #[test]
    fn scope_i16_signal_chunked_correctly() {
        let samples: Vec<(u64, SignalValue)> = (0..50u64)
            .map(|t| (t, SignalValue::I16(t as i16 * 100)))
            .collect();
        let chunks = chunk_signal("sig-i16", "rev", &samples, 10);
        assert_eq!(chunks.len(), 5);
        let r = reconstruct_signal(&chunks).unwrap();
        assert_eq!(r, samples);
    }

    #[test]
    fn scope_empty_signal_produces_no_chunks() {
        let chunks = chunk_signal("empty", "rev", &[], 16);
        assert!(chunks.is_empty());
    }

    #[test]
    fn scope_single_sample_produces_one_chunk() {
        let s = vec![(0u64, SignalValue::Bool(true))];
        let chunks = chunk_signal("s", "r", &s, 16);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].samples.len(), 1);
        assert_eq!(chunks[0].meta.sequence, 0);
        assert_eq!(chunks[0].meta.start_tick, 0);
    }

    #[test]
    fn scope_bytes_per_sample_values() {
        assert_eq!(SignalKind::Bool.bytes_per_sample(), 9);
        assert_eq!(SignalKind::I16.bytes_per_sample(), 10);
        assert_eq!(SignalKind::U8.bytes_per_sample(), 9);
    }

    #[test]
    fn scope_max_samples_per_64k_chunk_bool() {
        // 65536 / 9 = 7281 (integer division)
        assert_eq!(SignalKind::Bool.max_samples_per_64k_chunk(), 7281);
    }
}
