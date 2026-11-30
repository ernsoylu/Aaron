//! Project document schema types — schema version `aaron/1.0.0`.
//!
//! Canonical JSON rules:
//! - Object keys sorted lexicographically (UTF-8 byte order).
//! - Array element order preserved.
//! - Tick/duration counters stored as decimal strings (BigInt-safe for JS).
//! - Scale/bias stored as exact decimal strings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Schema version embedded in every project manifest.
pub const SCHEMA_VERSION: &str = "aaron/1.0.0";

/// A stable, opaque non-empty string identifier for any model entity.
/// Assigned at creation; never changed by editing.
pub type StableId = String;

/// BigInt-safe tick counter stored as a decimal string representation of `u64`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TickCount(pub String);

impl TickCount {
    pub fn from_u64(n: u64) -> Self {
        TickCount(n.to_string())
    }
    pub fn to_u64(&self) -> Result<u64, std::num::ParseIntError> {
        self.0.parse()
    }
}

impl Default for TickCount {
    fn default() -> Self {
        TickCount::from_u64(0)
    }
}

// ---------------------------------------------------------------------------
// Scalar types (P1)
// ---------------------------------------------------------------------------

/// Scalar signal and parameter types: `bool`, the `<stdint.h>` fixed-width
/// integers and IEEE-754 `float`/`double`. Serialized as `bool`, `i8` … `u64`,
/// `f32`, `f64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScalarType {
    /// C `bool` / `<stdbool.h>`
    Bool,
    /// C `int8_t`
    I8,
    /// C `uint8_t`
    U8,
    /// C `int16_t`
    I16,
    /// C `uint16_t`
    U16,
    /// C `int32_t`
    I32,
    /// C `uint32_t`
    U32,
    /// C `int64_t`
    I64,
    /// C `uint64_t`
    U64,
    /// C `float` (IEEE-754 binary32)
    F32,
    /// C `double` (IEEE-754 binary64)
    F64,
}

impl ScalarType {
    /// Every scalar type, in declaration order.
    pub const ALL: [ScalarType; 11] = [
        ScalarType::Bool, ScalarType::I8, ScalarType::U8, ScalarType::I16, ScalarType::U16,
        ScalarType::I32, ScalarType::U32, ScalarType::I64, ScalarType::U64,
        ScalarType::F32, ScalarType::F64,
    ];

    /// The C spelling of this type.
    pub fn c_name(self) -> &'static str {
        match self {
            ScalarType::Bool => "bool",
            ScalarType::I8 => "int8_t",
            ScalarType::U8 => "uint8_t",
            ScalarType::I16 => "int16_t",
            ScalarType::U16 => "uint16_t",
            ScalarType::I32 => "int32_t",
            ScalarType::U32 => "uint32_t",
            ScalarType::I64 => "int64_t",
            ScalarType::U64 => "uint64_t",
            ScalarType::F32 => "float",
            ScalarType::F64 => "double",
        }
    }

    /// Inclusive value range of an integer type; `None` for bool and floats.
    pub fn int_range(self) -> Option<(i128, i128)> {
        Some(match self {
            ScalarType::I8 => (i8::MIN as i128, i8::MAX as i128),
            ScalarType::U8 => (0, u8::MAX as i128),
            ScalarType::I16 => (i16::MIN as i128, i16::MAX as i128),
            ScalarType::U16 => (0, u16::MAX as i128),
            ScalarType::I32 => (i32::MIN as i128, i32::MAX as i128),
            ScalarType::U32 => (0, u32::MAX as i128),
            ScalarType::I64 => (i64::MIN as i128, i64::MAX as i128),
            ScalarType::U64 => (0, u64::MAX as i128),
            ScalarType::Bool | ScalarType::F32 | ScalarType::F64 => return None,
        })
    }

    pub fn is_int(self) -> bool {
        self.int_range().is_some()
    }

    pub fn is_float(self) -> bool {
        matches!(self, ScalarType::F32 | ScalarType::F64)
    }

    /// Integer or floating point (anything arithmetic, i.e. not bool).
    pub fn is_numeric(self) -> bool {
        self != ScalarType::Bool
    }

    /// Storage size in bytes.
    pub fn size_bytes(self) -> usize {
        match self {
            ScalarType::Bool | ScalarType::I8 | ScalarType::U8 => 1,
            ScalarType::I16 | ScalarType::U16 => 2,
            ScalarType::I32 | ScalarType::U32 | ScalarType::F32 => 4,
            ScalarType::I64 | ScalarType::U64 | ScalarType::F64 => 8,
        }
    }
}

// ---------------------------------------------------------------------------
// Port descriptor
// ---------------------------------------------------------------------------

/// Direction of a block port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortDirection {
    In,
    Out,
}

/// Describes a single port on a block instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortDescriptor {
    /// Stable identifier for this port within the project.
    pub id: StableId,
    /// Human-readable port name, e.g. `"minuend"` or `"out"`.
    pub name: String,
    /// Input or output.
    pub direction: PortDirection,
    /// Signal type carried by this port.
    pub signal_type: ScalarType,
    /// For input ports: `true` if a change here propagates to an output within
    /// the same tick (combinational / direct feedthrough). Used in cycle
    /// detection. Ignored on output ports.
    pub direct_feedthrough: bool,
}

// ---------------------------------------------------------------------------
// Block kinds (P1 palette)
// ---------------------------------------------------------------------------

/// P1 block kinds available in the library palette.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Inport,
    Outport,
    Constant,
    Parameter,
    Add,
    Subtract,
    Saturation,
    Cast,
    BoolAnd,
    BoolOr,
    BoolNot,
    Compare,
    Switch,
    BitwiseAnd,
    UnitDelay,
    Probe,
    // Library blocks (see `library.rs`).
    Ground,
    Terminator,
    Product,
    Divide,
    Gain,
    UnaryMinus,
    Abs,
    Sign,
    MinMax,
    DeadZone,
    Modulo,
    SaturationDynamic,
    Rounding,
    Logical,
    Bitwise,
    BitNot,
    Shift,
    Interval,
    Delay,
    Detect,
    Counter,
    Relay,
    RateLimiter,
    DiscreteIntegrator,
    LowPass,
    ConditionalHold,
    Pid,
    #[serde(rename = "lookup_1d")]
    Lookup1d,
}

// ---------------------------------------------------------------------------
// Block instance
// ---------------------------------------------------------------------------

/// A block instance in a model graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Stable identifier for this block within the project.
    pub id: StableId,
    /// Block kind (determines port schema, semantics and C emission).
    pub kind: BlockKind,
    /// Human-readable instance name.
    pub name: String,
    /// Ports in definition order. Schema is determined by `kind`.
    pub ports: Vec<PortDescriptor>,
    /// Kind-specific configuration as a JSON object. Use `{}` when empty.
    pub parameters: serde_json::Value,
}

// ---------------------------------------------------------------------------
// Connection
// ---------------------------------------------------------------------------

/// A directed wire between an output port and an input port.
/// Multiple connections from the same output implement fan-out.
/// Each input port has at most one writer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: StableId,
    /// ID of the output (source) port.
    pub from_port: StableId,
    /// ID of the input (sink) port.
    pub to_port: StableId,
}

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

/// A validated function graph: blocks connected by typed wires.
/// `blocks` and `connections` are semantically unordered; sort by `id` for
/// canonical JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: StableId,
    /// Human-readable function name (also the generated C symbol root).
    pub name: String,
    pub blocks: Vec<Block>,
    pub connections: Vec<Connection>,
}

// ---------------------------------------------------------------------------
// Project manifest
// ---------------------------------------------------------------------------

/// Top-level project manifest (`manifest.json` within the archive).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    /// Must equal [`SCHEMA_VERSION`].
    pub schema_version: String,
    /// Stable project identifier assigned at creation.
    pub project_id: StableId,
    /// Monotonically increasing revision counter as a decimal string.
    pub document_revision: String,
    /// Entry function model ID, if designated.
    pub entry_function: Option<StableId>,
    /// ISO 8601 creation timestamp — informational, excluded from semantic digest.
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Task configuration record (serialisable form for project documents)
// ---------------------------------------------------------------------------

/// A periodic task declared in the project document.
///
/// P1 supports exactly one task with `period_us = 10_000` and `offset_us = 0`.
/// Multiple tasks and non-zero offsets are P2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskConfigRecord {
    /// Stable identifier for this task.
    pub id: StableId,
    /// Human-readable task name.
    pub name: String,
    /// Period in integer microseconds. Must be > 0.
    pub period_us: u64,
    /// Phase offset in microseconds. Must be in `[0, period_us)`.
    pub offset_us: u64,
}

impl TaskConfigRecord {
    /// The default P1 10 ms task.
    pub fn default_10ms(id: impl Into<String>) -> Self {
        TaskConfigRecord {
            id: id.into(),
            name: "task_10ms".to_string(),
            period_us: 10_000,
            offset_us: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Dictionary — full P1 types (T06)
// ---------------------------------------------------------------------------

/// Full P1 dictionary entry: scalar signal/parameter with units, scaling,
/// initial value, tunability flag and C symbol mapping.
///
/// The `scale` and `bias` fields are stored as exact decimal strings so that
/// the numeric representation is never changed by floating-point rounding
/// during serialisation.
///
/// New optional fields use `#[serde(default, skip_serializing_if)]` so that
/// documents written by earlier revisions (which lack these fields) still
/// deserialise correctly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DictionaryEntry {
    /// Stable identifier for this dictionary entry.
    pub id: StableId,
    /// Human-readable entry name (also used as the C identifier root).
    pub name: String,
    /// P1 scalar type: `bool`, `i16` or `u8`.
    pub signal_type: ScalarType,
    /// Scale factor as an exact decimal string (e.g. `"0.1"`).
    /// `None` means scale = 1.  Must be nonzero for physical editing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<String>,
    /// Bias as an exact decimal string (e.g. `"0.0"`).
    /// `None` means bias = 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bias: Option<String>,
    /// Physical unit label for display (e.g. `"°C"`, `"%"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
    /// Initial raw value as a JSON number (i16/u8) or boolean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_value: Option<serde_json::Value>,
    /// True if this entry can be overridden at runtime by a calibration overlay.
    #[serde(default)]
    pub tunable: bool,
    /// C symbol name override.  `None` means use `name` directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c_symbol: Option<String>,
}

// ---------------------------------------------------------------------------
// Test vector / sample
// ---------------------------------------------------------------------------

/// A single signal sample at a tick, used in test vectors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalSample {
    /// Base-tick index as a decimal string.
    pub tick: TickCount,
    /// Typed signal value. P1: JSON number for i16/u8, JSON boolean for bool.
    pub value: serde_json::Value,
}

/// A test vector pairing inputs with expected outputs.
/// Full harness descriptor and authored case types are defined in T08.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestVector {
    pub id: StableId,
    pub description: String,
    /// Map from port ID → sample. BTreeMap ensures stable JSON key order.
    pub inputs: BTreeMap<StableId, SignalSample>,
    /// Map from port ID → expected sample.
    pub expected: BTreeMap<StableId, SignalSample>,
    /// If `true`, this vector must produce a Pass verdict in both MIL and SIL.
    pub must_pass: bool,
    /// For must_pass=false: the tick at which the failure must be reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub must_fail_at_tick: Option<TickCount>,
}

// ---------------------------------------------------------------------------
// Project document (combined, for round-trip tests)
// ---------------------------------------------------------------------------

/// Full project document combining all archive entries.
/// In production this is stored as separate JSON files inside the `.aaron` archive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDocument {
    pub manifest: ProjectManifest,
    pub models: Vec<Model>,
    pub dictionaries: Vec<DictionaryEntry>,
    /// Periodic tasks (P1: exactly one 10 ms task).
    #[serde(default)]
    pub tasks: Vec<TaskConfigRecord>,
    /// Test suites — full type defined in T08.
    pub test_suites: Vec<serde_json::Value>,
    /// Configuration sets — full type defined in T05/T06.
    pub configs: Vec<serde_json::Value>,
    /// Layout data (panel sizes, viewport, open documents).
    /// Excluded from semantic identity; has its own persistence lifecycle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<serde_json::Value>,
}

impl ProjectDocument {
    /// Create a minimal new project document with a stable ID, an empty model,
    /// an empty dictionary and the default 10 ms task (ARN-PROJ-001).
    pub fn new_empty(project_id: impl Into<String>, created_at: impl Into<String>) -> Self {
        let pid = project_id.into();
        ProjectDocument {
            manifest: ProjectManifest {
                schema_version: SCHEMA_VERSION.to_string(),
                project_id: pid.clone(),
                document_revision: "1".to_string(),
                entry_function: None,
                created_at: created_at.into(),
            },
            models: vec![Model {
                id: format!("{pid}-model-default"),
                name: "Model".to_string(),
                blocks: vec![],
                connections: vec![],
            }],
            dictionaries: vec![],
            tasks: vec![TaskConfigRecord::default_10ms(format!("{pid}-task-10ms"))],
            test_suites: vec![],
            configs: vec![],
            layout: None,
        }
    }
}

// ---------------------------------------------------------------------------
// F01 fixture document
// ---------------------------------------------------------------------------

/// The F01 `real-c-pipeline` fixture.
/// Defines a nested i16 subtraction graph with stable IDs and two test vectors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct F01FixtureDocument {
    pub fixture_id: String,
    pub description: String,
    pub manifest: ProjectManifest,
    pub model: Model,
    pub test_vectors: Vec<TestVector>,
    /// Correct result: `a - (b - c) = 10 - (7 - 2) = 5`.
    pub expected_result: i32,
    /// Wrong result if the emitter reassociates: `(a - b) - c = 1`.
    pub wrong_result_from_reassociation: i32,
}
