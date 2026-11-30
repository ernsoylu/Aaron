//! T06 — Transactional project and dictionary editing.
//!
//! Provides:
//!   - Archive security validation (paths, sizes, nesting, duplicates).
//!   - Project document helpers (`new_empty`, canonical JSON, ID uniqueness).
//!   - Schema version comparison and newer-schema error detection.
//!   - Migration backup framework (create backup before mutating; preserve on failure).
//!   - Physical ↔ raw value conversion with ties-to-even rounding.
//!
//! Requirements: ARN-PROJ-001, ARN-PROJ-002, ARN-PROJ-003, ARN-EDIT-003,
//!               ARN-DICT-001–004.
//! Fixtures: F07 `project-recovery`, F10 `calibration` (persistence aspects).

use std::collections::BTreeSet;
use serde_json;

use crate::schema::types::{
    Model, ProjectDocument, ScalarType, SCHEMA_VERSION,
};

// ---------------------------------------------------------------------------
// Archive size limits (design section 8)
// ---------------------------------------------------------------------------

/// Maximum compressed size of the whole archive.
pub const ARCHIVE_MAX_COMPRESSED_BYTES: u64 = 20 * 1024 * 1024; // 20 MiB
/// Maximum aggregate uncompressed size of all entries.
pub const ARCHIVE_MAX_UNCOMPRESSED_TOTAL: u64 = 100 * 1024 * 1024; // 100 MiB
/// Maximum uncompressed size of a single entry.
pub const ARCHIVE_MAX_ENTRY_BYTES: u64 = 10 * 1024 * 1024; // 10 MiB
/// Maximum number of entries.
pub const ARCHIVE_MAX_ENTRIES: usize = 1_000;
/// Maximum semantic nesting depth in any JSON entry.
pub const ARCHIVE_MAX_NESTING_DEPTH: usize = 64;

// ---------------------------------------------------------------------------
// In-memory archive representation
// ---------------------------------------------------------------------------

/// A single entry in the in-memory archive, before extraction.
/// Used in tests to build synthetic archives without a ZIP library.
#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    /// Slash-separated relative path, e.g. `"models/my-model.json"`.
    pub path: String,
    /// Raw bytes of the entry.
    pub content: Vec<u8>,
    /// True if this entry is a symbolic link (must be rejected).
    pub is_symlink: bool,
}

impl ArchiveEntry {
    /// Convenience constructor for a plain file entry.
    pub fn file(path: impl Into<String>, content: impl Into<Vec<u8>>) -> Self {
        ArchiveEntry {
            path: path.into(),
            content: content.into(),
            is_symlink: false,
        }
    }

    /// Convenience constructor for a symlink entry.
    pub fn symlink(path: impl Into<String>) -> Self {
        ArchiveEntry {
            path: path.into(),
            content: vec![],
            is_symlink: true,
        }
    }
}

/// An in-memory archive set for validation.
#[derive(Debug, Default)]
pub struct InMemoryArchive {
    /// All entries (order is irrelevant for security checks).
    pub entries: Vec<ArchiveEntry>,
    /// Total compressed size as reported by the ZIP central directory.
    /// In tests this is set explicitly; for real ZIP files it comes from the
    /// central-directory header.
    pub reported_compressed_total: u64,
}

impl InMemoryArchive {
    pub fn new() -> Self {
        InMemoryArchive::default()
    }

    pub fn add(&mut self, entry: ArchiveEntry) {
        self.entries.push(entry);
    }

    /// Total uncompressed bytes across all entries.
    pub fn uncompressed_total(&self) -> u64 {
        self.entries.iter().map(|e| e.content.len() as u64).sum()
    }
}

// ---------------------------------------------------------------------------
// Archive validation error
// ---------------------------------------------------------------------------

/// Errors reported by [`validate_archive`].
#[derive(Debug, Clone, PartialEq)]
pub enum ArchiveError {
    /// Compressed size exceeds [`ARCHIVE_MAX_COMPRESSED_BYTES`].
    CompressedTooLarge { actual: u64, limit: u64 },
    /// Total uncompressed size exceeds [`ARCHIVE_MAX_UNCOMPRESSED_TOTAL`].
    UncompressedTotalTooLarge { actual: u64, limit: u64 },
    /// A single entry exceeds [`ARCHIVE_MAX_ENTRY_BYTES`].
    EntryTooLarge { path: String, actual: u64, limit: u64 },
    /// Entry count exceeds [`ARCHIVE_MAX_ENTRIES`].
    TooManyEntries { actual: usize, limit: usize },
    /// Entry path contains `..` (directory traversal).
    TraversalPath { path: String },
    /// Entry path is absolute (starts with `/` or `\`).
    AbsolutePath { path: String },
    /// Entry is a symbolic link.
    SymlinkEntry { path: String },
    /// Two entries share the same path.
    DuplicatePath { path: String },
    /// Entry path is not valid UTF-8.
    InvalidUtf8Path,
    /// A JSON entry exceeds the allowed semantic nesting depth.
    NestingTooDeep { path: String, depth: usize, limit: usize },
    /// JSON entry that must be a valid JSON object/array is malformed.
    InvalidJson { path: String, reason: String },
}

/// Validate the security and size limits of an in-memory archive.
///
/// Returns all discovered violations; an empty vec means the archive passed.
/// Validation proceeds even after finding the first violation so callers see
/// the full problem set.
pub fn validate_archive(archive: &InMemoryArchive) -> Vec<ArchiveError> {
    let mut errors: Vec<ArchiveError> = Vec::new();

    // 1. Compressed total size.
    if archive.reported_compressed_total > ARCHIVE_MAX_COMPRESSED_BYTES {
        errors.push(ArchiveError::CompressedTooLarge {
            actual: archive.reported_compressed_total,
            limit: ARCHIVE_MAX_COMPRESSED_BYTES,
        });
    }

    // 2. Entry count.
    if archive.entries.len() > ARCHIVE_MAX_ENTRIES {
        errors.push(ArchiveError::TooManyEntries {
            actual: archive.entries.len(),
            limit: ARCHIVE_MAX_ENTRIES,
        });
    }

    // 3. Per-entry and aggregate checks.
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();
    let mut uncompressed_total: u64 = 0;

    for entry in &archive.entries {
        // Symlink.
        if entry.is_symlink {
            errors.push(ArchiveError::SymlinkEntry {
                path: entry.path.clone(),
            });
        }

        // Absolute path.
        if entry.path.starts_with('/') || entry.path.starts_with('\\') {
            errors.push(ArchiveError::AbsolutePath {
                path: entry.path.clone(),
            });
        }

        // Path traversal.
        for component in entry.path.split('/') {
            if component == ".." {
                errors.push(ArchiveError::TraversalPath {
                    path: entry.path.clone(),
                });
                break;
            }
        }

        // Duplicate path.
        if !seen_paths.insert(entry.path.clone()) {
            errors.push(ArchiveError::DuplicatePath {
                path: entry.path.clone(),
            });
        }

        // Per-entry size.
        let entry_size = entry.content.len() as u64;
        if entry_size > ARCHIVE_MAX_ENTRY_BYTES {
            errors.push(ArchiveError::EntryTooLarge {
                path: entry.path.clone(),
                actual: entry_size,
                limit: ARCHIVE_MAX_ENTRY_BYTES,
            });
        }

        uncompressed_total = uncompressed_total.saturating_add(entry_size);

        // JSON nesting depth (only for .json entries).
        if entry.path.ends_with(".json") {
            match serde_json::from_slice::<serde_json::Value>(&entry.content) {
                Err(e) => {
                    errors.push(ArchiveError::InvalidJson {
                        path: entry.path.clone(),
                        reason: e.to_string(),
                    });
                }
                Ok(val) => {
                    let depth = json_max_depth(&val, 0);
                    if depth > ARCHIVE_MAX_NESTING_DEPTH {
                        errors.push(ArchiveError::NestingTooDeep {
                            path: entry.path.clone(),
                            depth,
                            limit: ARCHIVE_MAX_NESTING_DEPTH,
                        });
                    }
                }
            }
        }
    }

    // 4. Aggregate uncompressed size.
    if uncompressed_total > ARCHIVE_MAX_UNCOMPRESSED_TOTAL {
        errors.push(ArchiveError::UncompressedTotalTooLarge {
            actual: uncompressed_total,
            limit: ARCHIVE_MAX_UNCOMPRESSED_TOTAL,
        });
    }

    errors
}

/// Compute the maximum JSON nesting depth of a value.
fn json_max_depth(value: &serde_json::Value, current: usize) -> usize {
    // Guard against stack overflow on pathologically deep inputs.
    if current >= ARCHIVE_MAX_NESTING_DEPTH + 2 {
        return current;
    }
    match value {
        serde_json::Value::Object(map) => map
            .values()
            .map(|v| json_max_depth(v, current + 1))
            .max()
            .unwrap_or(current),
        serde_json::Value::Array(arr) => arr
            .iter()
            .map(|v| json_max_depth(v, current + 1))
            .max()
            .unwrap_or(current),
        _ => current,
    }
}

// ---------------------------------------------------------------------------
// Project document validation (semantic checks)
// ---------------------------------------------------------------------------

/// Errors reported by [`validate_project_document`].
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectError {
    /// The manifest `schema_version` is newer than the supported version.
    /// The document must not be opened or modified.
    NewerSchema { found: String, supported: String },
    /// The manifest `schema_version` is unrecognised (neither current nor older).
    UnknownSchema { found: String },
    /// Two blocks in the same model share the same stable ID.
    DuplicateBlockId { model_id: String, block_id: String },
    /// Two connections in the same model share the same stable ID.
    DuplicateConnectionId { model_id: String, conn_id: String },
    /// Two ports in the same block share the same stable ID.
    DuplicatePortId { model_id: String, block_id: String, port_id: String },
    /// A connection references a port ID that does not exist.
    UnresolvedPortRef {
        model_id: String,
        conn_id: String,
        port_id: String,
    },
    /// Two dictionary entries share the same stable ID.
    DuplicateDictionaryId { entry_id: String },
    /// Two tasks share the same stable ID.
    DuplicateTaskId { task_id: String },
    /// JSON deserialisation of the document failed.
    MalformedJson { reason: String },
}

/// Validate a project document JSON string and return all semantic errors.
///
/// Checks performed:
/// 1. Schema version comparison (newer → [`ProjectError::NewerSchema`]).
/// 2. Unique block, connection, port and dictionary IDs.
/// 3. All connection endpoint port IDs resolve to actual ports.
pub fn validate_project_document(json: &str) -> Result<ProjectDocument, Vec<ProjectError>> {
    let doc: ProjectDocument = match serde_json::from_str(json) {
        Ok(d) => d,
        Err(e) => return Err(vec![ProjectError::MalformedJson { reason: e.to_string() }]),
    };

    let mut errors: Vec<ProjectError> = Vec::new();

    // 1. Schema version.
    match compare_schema_versions(&doc.manifest.schema_version, SCHEMA_VERSION) {
        std::cmp::Ordering::Greater => {
            errors.push(ProjectError::NewerSchema {
                found: doc.manifest.schema_version.clone(),
                supported: SCHEMA_VERSION.to_string(),
            });
            // Abort early — cannot safely interpret a newer document.
            return Err(errors);
        }
        std::cmp::Ordering::Equal => {}
        std::cmp::Ordering::Less => {
            // Older schema — migration needed but not an outright error here.
        }
    }

    // 2. Per-model checks.
    for model in &doc.models {
        validate_model_ids(model, &mut errors);
    }

    // 3. Dictionary ID uniqueness.
    let mut dict_ids: BTreeSet<&str> = BTreeSet::new();
    for entry in &doc.dictionaries {
        if !dict_ids.insert(entry.id.as_str()) {
            errors.push(ProjectError::DuplicateDictionaryId {
                entry_id: entry.id.clone(),
            });
        }
    }

    // 4. Task ID uniqueness.
    let mut task_ids: BTreeSet<&str> = BTreeSet::new();
    for task in &doc.tasks {
        if !task_ids.insert(task.id.as_str()) {
            errors.push(ProjectError::DuplicateTaskId {
                task_id: task.id.clone(),
            });
        }
    }

    if errors.is_empty() {
        Ok(doc)
    } else {
        Err(errors)
    }
}

fn validate_model_ids(model: &Model, errors: &mut Vec<ProjectError>) {
    // Collect all port IDs for reference resolution.
    let mut port_ids: BTreeSet<&str> = BTreeSet::new();
    let mut block_ids: BTreeSet<&str> = BTreeSet::new();
    let mut conn_ids: BTreeSet<&str> = BTreeSet::new();

    for block in &model.blocks {
        if !block_ids.insert(block.id.as_str()) {
            errors.push(ProjectError::DuplicateBlockId {
                model_id: model.id.clone(),
                block_id: block.id.clone(),
            });
        }
        let mut local_port_ids: BTreeSet<&str> = BTreeSet::new();
        for port in &block.ports {
            if !local_port_ids.insert(port.id.as_str()) {
                errors.push(ProjectError::DuplicatePortId {
                    model_id: model.id.clone(),
                    block_id: block.id.clone(),
                    port_id: port.id.clone(),
                });
            }
            port_ids.insert(port.id.as_str());
        }
    }

    for conn in &model.connections {
        if !conn_ids.insert(conn.id.as_str()) {
            errors.push(ProjectError::DuplicateConnectionId {
                model_id: model.id.clone(),
                conn_id: conn.id.clone(),
            });
        }
        // Resolve from_port and to_port.
        if !port_ids.contains(conn.from_port.as_str()) {
            errors.push(ProjectError::UnresolvedPortRef {
                model_id: model.id.clone(),
                conn_id: conn.id.clone(),
                port_id: conn.from_port.clone(),
            });
        }
        if !port_ids.contains(conn.to_port.as_str()) {
            errors.push(ProjectError::UnresolvedPortRef {
                model_id: model.id.clone(),
                conn_id: conn.id.clone(),
                port_id: conn.to_port.clone(),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Schema version comparison
// ---------------------------------------------------------------------------

/// Compare two `"major/N.M.P"` schema version strings.
///
/// Only the numeric parts after the namespace prefix are compared.
/// Returns [`std::cmp::Ordering::Greater`] when `a` is newer than `b`.
pub fn compare_schema_versions(a: &str, b: &str) -> std::cmp::Ordering {
    parse_semver(a).cmp(&parse_semver(b))
}

/// Parse `"namespace/N.M.P"` → `(N, M, P)`.  Unknown formats map to `(0,0,0)`.
fn parse_semver(version: &str) -> (u32, u32, u32) {
    let numeric = version
        .splitn(2, '/')
        .nth(1)
        .unwrap_or("0.0.0");
    let parts: Vec<u32> = numeric
        .split('.')
        .map(|s| s.parse::<u32>().unwrap_or(0))
        .collect();
    (
        parts.first().copied().unwrap_or(0),
        parts.get(1).copied().unwrap_or(0),
        parts.get(2).copied().unwrap_or(0),
    )
}

// ---------------------------------------------------------------------------
// Migration backup framework
// ---------------------------------------------------------------------------

/// A backup of a project document taken before migration is attempted.
///
/// The backup bytes are always the original un-modified content.  If migration
/// fails the caller MUST NOT overwrite the stored file; the backup bytes here
/// serve as the recovery artefact.
#[derive(Debug, Clone)]
pub struct MigrationBackup {
    /// Schema version string from the original document's manifest.
    pub original_schema_version: String,
    /// Original document bytes, preserved regardless of migration outcome.
    pub original_document_bytes: Vec<u8>,
}

impl MigrationBackup {
    /// Create a backup from raw document bytes and its detected version.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>, version: impl Into<String>) -> Self {
        MigrationBackup {
            original_schema_version: version.into(),
            original_document_bytes: bytes.into(),
        }
    }

    /// Confirm that the backup bytes are still intact.
    pub fn is_intact(&self, expected: &[u8]) -> bool {
        self.original_document_bytes == expected
    }
}

/// Errors that can occur when attempting schema migration.
#[derive(Debug, Clone, PartialEq)]
pub enum MigrationError {
    /// Document uses a schema version newer than this engine supports.
    /// The document must not be opened or modified.
    NewerSchema { found: String, supported: String },
    /// Migration was attempted but failed.
    /// The backup bytes in [`MigrationBackup`] are preserved.
    MigrationFailed { from_version: String, reason: String },
}

/// Attempt to migrate a project document from an older schema version to the
/// current one.
///
/// Returns:
/// - `Ok((migrated_bytes, None))` if no migration was needed (already current).
/// - `Ok((migrated_bytes, Some(backup)))` if migration succeeded.
/// - `Err(MigrationError::NewerSchema { .. })` if the document is too new.
/// - `Err(MigrationError::MigrationFailed { .. })` if migration failed; the
///   caller must retain the [`MigrationBackup`] bytes for recovery.
pub fn migrate_project_document(
    document_bytes: &[u8],
) -> Result<(Vec<u8>, Option<MigrationBackup>), (MigrationError, Option<MigrationBackup>)> {
    // Parse only the manifest to detect schema version without full deserialization.
    let found_version = detect_schema_version(document_bytes).unwrap_or_default();

    match compare_schema_versions(&found_version, SCHEMA_VERSION) {
        std::cmp::Ordering::Greater => Err((
            MigrationError::NewerSchema {
                found: found_version,
                supported: SCHEMA_VERSION.to_string(),
            },
            None,
        )),
        std::cmp::Ordering::Equal => Ok((document_bytes.to_vec(), None)),
        std::cmp::Ordering::Less => {
            // Create backup BEFORE attempting migration.
            let backup = MigrationBackup::from_bytes(document_bytes, &found_version);
            // P1 has only one schema version; older versions cannot be migrated
            // automatically.  Return a MigrationFailed error while preserving backup.
            Err((
                MigrationError::MigrationFailed {
                    from_version: found_version,
                    reason: "automatic migration from this version is not supported in P1"
                        .to_string(),
                },
                Some(backup),
            ))
        }
    }
}

/// Extract the `schema_version` field from a project manifest JSON blob.
/// Returns `None` on parse failure.
pub fn detect_schema_version(document_bytes: &[u8]) -> Option<String> {
    // Parse as a loosely-typed JSON map; look for `manifest.schema_version` or
    // a top-level `schema_version` key.
    let v: serde_json::Value = serde_json::from_slice(document_bytes).ok()?;
    // ProjectDocument wraps the manifest under "manifest".
    if let Some(sv) = v
        .get("manifest")
        .and_then(|m| m.get("schema_version"))
        .and_then(|s| s.as_str())
    {
        return Some(sv.to_string());
    }
    // F01 fixture-style: top-level `schema_version` inside the manifest.
    if let Some(sv) = v
        .get("schema_version")
        .and_then(|s| s.as_str())
    {
        return Some(sv.to_string());
    }
    None
}

// ---------------------------------------------------------------------------
// Physical ↔ raw value conversion
// ---------------------------------------------------------------------------

/// Round `x` to the nearest integer using ties-to-even (banker's rounding).
///
/// This is what Python's `round()` and Excel's `ROUND()` produce for `.5`
/// cases, and what the design spec requires for physical-value editing.
pub fn round_ties_to_even(x: f64) -> i64 {
    let floor = x.floor();
    let frac = x - floor;
    let floor_i = floor as i64;
    if (frac - 0.5).abs() < f64::EPSILON * 4.0 {
        // Exactly at the midpoint: select the even neighbour.
        if floor_i % 2 == 0 {
            floor_i
        } else {
            floor_i + 1
        }
    } else {
        x.round() as i64
    }
}

/// Convert a physical value back to a raw integer using the entry's scale/bias.
///
/// Formula: `raw = round_ties_to_even((physical - bias) / scale)`
///
/// Returns `None` if scale/bias cannot be parsed, scale is zero, the result
/// overflows the type range, or the type is a float (no raw encoding).
pub fn physical_to_raw(
    physical: f64,
    scale_str: Option<&str>,
    bias_str: Option<&str>,
    signal_type: &ScalarType,
) -> Option<i64> {
    let scale: f64 = scale_str.unwrap_or("1.0").parse().ok()?;
    let bias: f64 = bias_str.unwrap_or("0.0").parse().ok()?;
    if scale == 0.0 {
        return None;
    }
    let raw_f = (physical - bias) / scale;
    let raw_i = round_ties_to_even(raw_f);

    // Clamp to type bounds. Floats store the physical value directly and have
    // no raw integer encoding.
    let (lo, hi) = match signal_type {
        ScalarType::Bool => (0, 1),
        t => t.int_range()?,
    };
    if (raw_i as i128) < lo || (raw_i as i128) > hi {
        return None; // out of range — caller must reject the edit
    }
    Some(raw_i)
}

// ---------------------------------------------------------------------------
// Tests — `cargo test -p aaron-core project`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::canonical::canonical_json_string;
    use crate::schema::types::{
        Block, BlockKind, Connection, DictionaryEntry, ProjectDocument,
        ScalarType, TickCount, SCHEMA_VERSION,
    };
    use proptest::prelude::*;

    // -----------------------------------------------------------------------
    // Helper: build a minimal valid project document JSON
    // -----------------------------------------------------------------------

    fn minimal_project_doc() -> ProjectDocument {
        ProjectDocument::new_empty("proj-test-01", "2026-11-29T00:00:00Z")
    }

    fn minimal_project_json() -> String {
        canonical_json_string(&minimal_project_doc()).unwrap()
    }

    // -----------------------------------------------------------------------
    // F07 — Archive round-trip
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_archive_round_trip() {
        let doc = minimal_project_doc();
        let json = canonical_json_string(&doc).expect("serialize");
        let restored: ProjectDocument =
            serde_json::from_str(&json).expect("deserialize");

        assert_eq!(doc.manifest.project_id, restored.manifest.project_id);
        assert_eq!(doc.manifest.schema_version, restored.manifest.schema_version);
        assert_eq!(doc.manifest.document_revision, restored.manifest.document_revision);
        assert_eq!(doc.dictionaries.len(), restored.dictionaries.len());
        assert_eq!(doc.tasks.len(), restored.tasks.len());
        assert_eq!(doc.tasks[0].period_us, restored.tasks[0].period_us);
        assert_eq!(doc.tasks[0].offset_us, restored.tasks[0].offset_us);
    }

    // -----------------------------------------------------------------------
    // F07 — Archive size limit violations
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_archive_oversized_compressed_rejected() {
        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("manifest.json", b"{}".as_ref()));
        archive.reported_compressed_total = ARCHIVE_MAX_COMPRESSED_BYTES + 1;

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::CompressedTooLarge { .. })),
            "must report CompressedTooLarge when compressed size exceeds 20 MiB"
        );
    }

    #[test]
    fn project_f07_archive_oversized_uncompressed_total_rejected() {
        let mut archive = InMemoryArchive::new();
        // Add two entries whose combined uncompressed size exceeds 100 MiB.
        // We use a single entry of ARCHIVE_MAX_ENTRY_BYTES (10 MiB) repeated 11 times
        // to exceed 100 MiB total. We set entry sizes via reported_compressed_total
        // but the actual uncompressed check uses entry.content.len().
        //
        // Simpler: add one entry that is 101 MiB (bypasses per-entry limit
        // too, but that's fine — both errors are reported).
        let big_entry = vec![0u8; (ARCHIVE_MAX_UNCOMPRESSED_TOTAL + 1) as usize];
        archive.add(ArchiveEntry::file("big.bin", big_entry));
        archive.reported_compressed_total = ARCHIVE_MAX_COMPRESSED_BYTES; // OK compressed

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::UncompressedTotalTooLarge { .. })),
            "must report UncompressedTotalTooLarge when aggregate exceeds 100 MiB; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_entry_too_large_rejected() {
        let mut archive = InMemoryArchive::new();
        let big = vec![0u8; (ARCHIVE_MAX_ENTRY_BYTES + 1) as usize];
        archive.add(ArchiveEntry::file("models/huge.json", big));

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::EntryTooLarge { .. })),
            "must report EntryTooLarge when a single entry exceeds 10 MiB"
        );
    }

    #[test]
    fn project_f07_archive_too_many_entries_rejected() {
        let mut archive = InMemoryArchive::new();
        for i in 0..=ARCHIVE_MAX_ENTRIES {
            archive.add(ArchiveEntry::file(format!("file-{i}.txt"), b"x".as_ref()));
        }

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::TooManyEntries { .. })),
            "must report TooManyEntries when entry count exceeds 1000"
        );
    }

    // -----------------------------------------------------------------------
    // F07 — Path security
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_archive_traversal_path_rejected() {
        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("../secret.txt", b"evil"));

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::TraversalPath { .. })),
            "must report TraversalPath for '../' component; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_nested_traversal_rejected() {
        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("models/../../../etc/passwd", b"evil"));

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::TraversalPath { .. })),
            "must report TraversalPath for nested '..' component; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_absolute_path_rejected() {
        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("/etc/passwd", b"evil"));

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::AbsolutePath { .. })),
            "must report AbsolutePath for '/etc/passwd'; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_symlink_rejected() {
        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::symlink("manifest.json"));

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::SymlinkEntry { .. })),
            "must report SymlinkEntry for symlinks; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_duplicate_path_rejected() {
        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("manifest.json", b"{}"));
        archive.add(ArchiveEntry::file("manifest.json", b"{}2")); // duplicate

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::DuplicatePath { .. })),
            "must report DuplicatePath for repeated path; got: {errors:?}"
        );
    }

    // -----------------------------------------------------------------------
    // F07 — JSON nesting depth
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_archive_deep_nesting_rejected() {
        // Build a JSON value with ARCHIVE_MAX_NESTING_DEPTH + 2 levels.
        let mut val = serde_json::json!("leaf");
        for _ in 0..(ARCHIVE_MAX_NESTING_DEPTH + 2) {
            val = serde_json::json!({ "n": val });
        }
        let json_bytes = serde_json::to_vec(&val).unwrap();

        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("models/deep.json", json_bytes));

        let errors = validate_archive(&archive);
        assert!(
            errors.iter().any(|e| matches!(e, ArchiveError::NestingTooDeep { .. })),
            "must report NestingTooDeep for depth > 64; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_valid_nesting_accepted() {
        // A JSON value with exactly ARCHIVE_MAX_NESTING_DEPTH levels is fine.
        let mut val = serde_json::json!("leaf");
        for _ in 0..ARCHIVE_MAX_NESTING_DEPTH {
            val = serde_json::json!({ "n": val });
        }
        let json_bytes = serde_json::to_vec(&val).unwrap();

        let mut archive = InMemoryArchive::new();
        archive.add(ArchiveEntry::file("models/ok.json", json_bytes));

        let errors = validate_archive(&archive);
        assert!(
            !errors.iter().any(|e| matches!(e, ArchiveError::NestingTooDeep { .. })),
            "must NOT report NestingTooDeep for depth == 64; got: {errors:?}"
        );
    }

    // -----------------------------------------------------------------------
    // F07 — Semantic document validation
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_archive_duplicate_block_ids_rejected() {
        // Build a document with two blocks that share the same ID.
        let mut doc = minimal_project_doc();
        let dup_block = Block {
            id: "blk-dup".to_string(),
            kind: BlockKind::Constant,
            name: "A".to_string(),
            ports: vec![],
            parameters: serde_json::json!({}),
        };
        doc.models[0].blocks.push(dup_block.clone());
        doc.models[0].blocks.push(dup_block);

        let json = canonical_json_string(&doc).unwrap();
        let errors = validate_project_document(&json).unwrap_err();
        assert!(
            errors.iter().any(|e| matches!(e, ProjectError::DuplicateBlockId { .. })),
            "must report DuplicateBlockId; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_archive_unresolved_port_reference_rejected() {
        let mut doc = minimal_project_doc();
        // Add a connection that points to nonexistent port IDs.
        doc.models[0].connections.push(Connection {
            id: "conn-dangling".to_string(),
            from_port: "ghost-port-out".to_string(),
            to_port: "ghost-port-in".to_string(),
        });

        let json = canonical_json_string(&doc).unwrap();
        let errors = validate_project_document(&json).unwrap_err();
        assert!(
            errors.iter().any(|e| matches!(e, ProjectError::UnresolvedPortRef { .. })),
            "must report UnresolvedPortRef for dangling connection; got: {errors:?}"
        );
    }

    // -----------------------------------------------------------------------
    // F07 — Newer schema rejection
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_newer_schema_rejected() {
        // Create a document with a future schema version.
        let json = serde_json::json!({
            "manifest": {
                "schema_version": "aaron/99.0.0",
                "project_id": "proj-future",
                "document_revision": "1",
                "entry_function": null,
                "created_at": "2026-11-29T00:00:00Z"
            },
            "models": [],
            "dictionaries": [],
            "tasks": [],
            "test_suites": [],
            "configs": []
        });
        let json_str = serde_json::to_string(&json).unwrap();

        let errors = validate_project_document(&json_str).unwrap_err();
        assert!(
            errors.iter().any(|e| matches!(e, ProjectError::NewerSchema { .. })),
            "must report NewerSchema for version 99.0.0; got: {errors:?}"
        );
    }

    #[test]
    fn project_f07_current_schema_accepted() {
        let json = minimal_project_json();
        let result = validate_project_document(&json);
        assert!(result.is_ok(), "current schema must be accepted; got: {result:?}");
    }

    // -----------------------------------------------------------------------
    // F07 — Migration backup preservation
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_failed_migration_preserves_backup() {
        // Simulate a document with an old schema version ("aaron/0.9.0").
        let old_doc_bytes = serde_json::json!({
            "manifest": {
                "schema_version": "aaron/0.9.0",
                "project_id": "proj-old",
                "document_revision": "1",
                "entry_function": null,
                "created_at": "2026-01-01T00:00:00Z"
            },
            "models": [],
            "dictionaries": [],
            "test_suites": [],
            "configs": []
        });
        let original_bytes = serde_json::to_vec(&old_doc_bytes).unwrap();

        // Attempt migration — must fail with a preserved backup.
        let result = migrate_project_document(&original_bytes);
        match result {
            Err((MigrationError::MigrationFailed { .. }, Some(backup))) => {
                // The backup must contain the unmodified original bytes.
                assert!(
                    backup.is_intact(&original_bytes),
                    "backup bytes must equal the original document bytes"
                );
                assert_eq!(backup.original_schema_version, "aaron/0.9.0");
            }
            other => panic!("expected MigrationFailed with backup; got: {other:?}"),
        }
    }

    #[test]
    fn project_f07_newer_schema_migration_blocked() {
        // A document with a schema version newer than supported must be blocked outright.
        let future_bytes = serde_json::json!({
            "manifest": {
                "schema_version": "aaron/99.0.0",
                "project_id": "proj-future",
                "document_revision": "1",
                "entry_function": null,
                "created_at": "2026-11-29T00:00:00Z"
            },
            "models": [],
            "dictionaries": [],
            "test_suites": [],
            "configs": []
        });
        let bytes = serde_json::to_vec(&future_bytes).unwrap();

        let result = migrate_project_document(&bytes);
        assert!(
            matches!(result, Err((MigrationError::NewerSchema { .. }, None))),
            "newer schema must yield NewerSchema error with no backup; got: {result:?}"
        );
    }

    #[test]
    fn project_f07_current_schema_needs_no_migration() {
        let bytes = minimal_project_json().into_bytes();
        let result = migrate_project_document(&bytes);
        assert!(
            matches!(result, Ok((_, None))),
            "current schema must pass without a backup; got: {result:?}"
        );
    }

    // -----------------------------------------------------------------------
    // F07 — Lossless large tick counter
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_lossless_large_tick_counter() {
        // u64::MAX must survive a JSON round-trip as a decimal string.
        let max_tick = TickCount::from_u64(u64::MAX);
        let json = serde_json::to_string(&max_tick).expect("serialize");
        // Must be a JSON string, not a number (BigInt-safe).
        assert!(
            json.starts_with('"'),
            "TickCount must serialise as a JSON string, got: {json}"
        );
        let restored: TickCount = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            restored.to_u64().unwrap(),
            u64::MAX,
            "u64::MAX must survive a JSON round-trip losslessly"
        );
    }

    #[test]
    fn project_f07_js_safe_integer_boundary_tick() {
        // 2^53 − 1 is the largest integer representable exactly as an f64 / JS Number.
        // Values above this must still round-trip correctly via the decimal string encoding.
        let above_js_safe: u64 = (1u64 << 53) + 1;
        let tick = TickCount::from_u64(above_js_safe);
        let json = serde_json::to_string(&tick).unwrap();
        let restored: TickCount = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.to_u64().unwrap(), above_js_safe);
    }

    // -----------------------------------------------------------------------
    // F07 — New project has the default 10 ms task (ARN-PROJ-001)
    // -----------------------------------------------------------------------

    #[test]
    fn project_f07_new_empty_project_has_default_task() {
        let doc = ProjectDocument::new_empty("proj-new", "2026-11-29T00:00:00Z");
        assert_eq!(doc.tasks.len(), 1, "new project must have exactly one task");
        let task = &doc.tasks[0];
        assert_eq!(task.period_us, 10_000, "default task must have period = 10 000 µs");
        assert_eq!(task.offset_us, 0, "default task must have offset = 0");
        assert!(!task.id.is_empty(), "default task must have a non-empty stable ID");
        assert!(
            !task.name.is_empty(),
            "default task must have a non-empty name"
        );
    }

    // -----------------------------------------------------------------------
    // F10 — Full DictionaryEntry serialisation (P1 fields)
    // -----------------------------------------------------------------------

    #[test]
    fn project_f10_dictionary_entry_full_serialization() {
        let entry = DictionaryEntry {
            id: "dict-temp-raw".to_string(),
            name: "temp_raw".to_string(),
            signal_type: ScalarType::I16,
            scale: Some("0.1".to_string()),
            bias: Some("0.0".to_string()),
            units: Some("°C".to_string()),
            initial_value: Some(serde_json::json!(0)),
            tunable: false,
            c_symbol: Some("temp_raw".to_string()),
        };
        let json = serde_json::to_string(&entry).unwrap();
        let restored: DictionaryEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(entry, restored);
        assert_eq!(restored.scale.as_deref(), Some("0.1"));
        assert_eq!(restored.units.as_deref(), Some("°C"));
    }

    #[test]
    fn project_f10_dictionary_entry_minimal_deserializes() {
        // A minimal entry (only id/name/signal_type — the T01-T05 stub format)
        // must still deserialise with the new optional fields defaulting to None/false.
        let json = r#"{"id":"e1","name":"sig","signal_type":"i16"}"#;
        let entry: DictionaryEntry = serde_json::from_str(json).unwrap();
        assert_eq!(entry.id, "e1");
        assert_eq!(entry.scale, None);
        assert_eq!(entry.bias, None);
        assert_eq!(entry.units, None);
        assert_eq!(entry.initial_value, None);
        assert!(!entry.tunable);
        assert_eq!(entry.c_symbol, None);
    }

    // -----------------------------------------------------------------------
    // F10 — Physical ↔ raw conversion
    // -----------------------------------------------------------------------

    #[test]
    fn project_f10_physical_edit_round_trip_870() {
        // 870 raw, scale=0.1, bias=0.0 → physical 87.0 → raw 870.
        let raw_original: i16 = 870;
        let scale = "0.1";
        let bias = "0.0";
        let physical = raw_original as f64 * 0.1_f64 + 0.0_f64;
        assert!((physical - 87.0).abs() < 1e-9, "physical must be 87.0");

        let raw_back = physical_to_raw(physical, Some(scale), Some(bias), &ScalarType::I16)
            .expect("must compute raw");
        assert_eq!(
            raw_back, 870,
            "physical 87.0 must convert back to raw 870"
        );
    }

    #[test]
    fn project_f10_physical_edit_round_trip_tie_even() {
        // Test ties-to-even rounding: 2.5 / 1.0 = 2.5 → rounds to 2 (even).
        let raw = physical_to_raw(2.5, Some("1.0"), Some("0.0"), &ScalarType::I16).unwrap();
        assert_eq!(raw, 2, "2.5 must round to 2 (ties-to-even)");

        // 3.5 / 1.0 = 3.5 → rounds to 4 (even).
        let raw2 = physical_to_raw(3.5, Some("1.0"), Some("0.0"), &ScalarType::I16).unwrap();
        assert_eq!(raw2, 4, "3.5 must round to 4 (ties-to-even)");
    }

    #[test]
    fn project_f10_physical_out_of_range_rejected() {
        // Physical value that maps to raw > i16::MAX must be rejected.
        let result = physical_to_raw(
            i16::MAX as f64 + 100.0,
            Some("1.0"),
            Some("0.0"),
            &ScalarType::I16,
        );
        assert!(
            result.is_none(),
            "out-of-range physical must be rejected (got {result:?})"
        );
    }

    #[test]
    fn project_f10_physical_zero_scale_rejected() {
        let result = physical_to_raw(50.0, Some("0.0"), Some("0.0"), &ScalarType::I16);
        assert!(result.is_none(), "zero scale must be rejected");
    }

    // -----------------------------------------------------------------------
    // Property 2: Project document round-trip
    // -----------------------------------------------------------------------

    proptest! {
        /// **Validates: Requirements 8.10**
        ///
        /// Property 2: Project document round-trip.
        /// For any valid project document, serializing then deserializing shall
        /// produce a project with the same stable IDs, signal types, calibration
        /// values and test expectations.
        ///
        /// Here we verify the structural identity: stable IDs in the manifest
        /// and tasks survive JSON serialization.
        #[test]
        fn project_round_trip_property(
            project_id in "[a-z][a-z0-9-]{0,15}",
            task_period_us in 1_000u64..=100_000u64,
        ) {
            let mut doc = ProjectDocument::new_empty(
                format!("proj-{project_id}"),
                "2026-11-29T00:00:00Z",
            );
            // Override the task period to exercise a range of values.
            if !doc.tasks.is_empty() {
                doc.tasks[0].period_us = task_period_us;
            }

            let json = canonical_json_string(&doc).map_err(|e| e.to_string()).unwrap();
            let restored: ProjectDocument = serde_json::from_str(&json).unwrap();

            prop_assert_eq!(
                doc.manifest.project_id,
                restored.manifest.project_id,
                "Property 2: project_id must survive round-trip"
            );
            prop_assert_eq!(
                doc.manifest.schema_version,
                restored.manifest.schema_version,
                "Property 2: schema_version must survive round-trip"
            );
            prop_assert_eq!(
                doc.tasks.len(),
                restored.tasks.len(),
                "Property 2: task count must survive round-trip"
            );
            if !doc.tasks.is_empty() {
                prop_assert_eq!(
                    doc.tasks[0].period_us,
                    restored.tasks[0].period_us,
                    "Property 2: task period_us must survive round-trip"
                );
                prop_assert_eq!(
                    doc.tasks[0].id.clone(),
                    restored.tasks[0].id.clone(),
                    "Property 2: task stable ID must survive round-trip"
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // Schema version comparison
    // -----------------------------------------------------------------------

    #[test]
    fn project_schema_version_newer_detected() {
        assert_eq!(
            compare_schema_versions("aaron/99.0.0", SCHEMA_VERSION),
            std::cmp::Ordering::Greater
        );
    }

    #[test]
    fn project_schema_version_equal_detected() {
        assert_eq!(
            compare_schema_versions(SCHEMA_VERSION, SCHEMA_VERSION),
            std::cmp::Ordering::Equal
        );
    }

    #[test]
    fn project_schema_version_older_detected() {
        assert_eq!(
            compare_schema_versions("aaron/0.9.0", SCHEMA_VERSION),
            std::cmp::Ordering::Less
        );
    }

    // -----------------------------------------------------------------------
    // detect_schema_version helper
    // -----------------------------------------------------------------------

    #[test]
    fn project_detect_schema_version_from_manifest() {
        let json = minimal_project_json();
        let found = detect_schema_version(json.as_bytes());
        assert_eq!(found.as_deref(), Some(SCHEMA_VERSION));
    }

    #[test]
    fn project_detect_schema_version_missing_returns_none() {
        let found = detect_schema_version(b"{}");
        assert_eq!(found, None);
    }

    // -----------------------------------------------------------------------
    // round_ties_to_even
    // -----------------------------------------------------------------------

    #[test]
    fn project_round_ties_to_even_cases() {
        assert_eq!(round_ties_to_even(0.5),   0); // 0.5 → 0 (even)
        assert_eq!(round_ties_to_even(1.5),   2); // 1.5 → 2 (even)
        assert_eq!(round_ties_to_even(2.5),   2); // 2.5 → 2 (even)
        assert_eq!(round_ties_to_even(3.5),   4); // 3.5 → 4 (even)
        assert_eq!(round_ties_to_even(4.5),   4); // 4.5 → 4 (even)
        assert_eq!(round_ties_to_even(-0.5),  0); // −0.5 → 0 (even) via floor=−1
        assert_eq!(round_ties_to_even(0.4),   0); // normal rounding
        assert_eq!(round_ties_to_even(0.6),   1); // normal rounding
        assert_eq!(round_ties_to_even(1.4),   1);
        assert_eq!(round_ties_to_even(1.6),   2);
    }
}
