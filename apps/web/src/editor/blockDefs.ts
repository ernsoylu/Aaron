/**
 * Port specifications for all P1 block kinds — T09.
 *
 * Requirements: ARN-BLOCK-001.
 */

import { SCALAR_TYPES, type BlockKind, type PortDescriptor, type ScalarType } from "../schema/types";

// ---------------------------------------------------------------------------
// Port spec type (internal)
// ---------------------------------------------------------------------------

interface PortSpec {
  suffix: string;
  name: string;
  direction: "in" | "out";
  signal_type: ScalarType;
  direct_feedthrough: boolean;
}

export interface BlockSpec {
  label: string;
  /** Ribbon group. */
  category?: Category;
  description: string;
  /** Non-colour type/rate cue text shown on the node (ARN-WORK-001.06, F15). */
  typeCue: string;
  ports: PortSpec[];
}

// ---------------------------------------------------------------------------
// Block specifications
// ---------------------------------------------------------------------------

export type Category = "Sources & Sinks" | "Math" | "Discontinuities" | "Logic & Bits" | "Routing" | "Discrete" | "Lookup";

/** Compact spec: inputs as [name, type, feedthrough?]; output type (omit for sinks). */
function lib(
  category: Category,
  label: string,
  description: string,
  typeCue: string,
  ins: [string, ScalarType, boolean?][],
  out?: ScalarType
): BlockSpec {
  const ports: PortSpec[] = ins.map(([name, t, dft], i) => ({
    suffix: ins.length > 1 ? `in${i}` : "in",
    name,
    direction: "in",
    signal_type: t,
    direct_feedthrough: dft ?? true,
  }));
  if (out) ports.push({ suffix: "out", name: "out", direction: "out", signal_type: out, direct_feedthrough: true });
  return { category, label, description, typeCue, ports };
}

export const BLOCK_SPECS: Record<BlockKind, BlockSpec> = {
  inport: {
    label: "Inport",
    description: "Function input port",
    typeCue: "[→ signal]",
    ports: [
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: false,
      },
    ],
  },
  outport: {
    label: "Outport",
    description: "Function output port",
    typeCue: "[signal →]",
    ports: [
      {
        suffix: "in",
        name: "in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
    ],
  },
  constant: {
    label: "Constant",
    description: "Constant numeric value",
    typeCue: "[const]",
    ports: [
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: false,
      },
    ],
  },
  parameter: {
    label: "Parameter",
    description: "Tunable calibration parameter",
    typeCue: "[cal]",
    ports: [
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: false,
      },
    ],
  },
  add: {
    label: "Add",
    description: "Add (integers saturate, floats IEEE)",
    typeCue: "[+, sat]",
    ports: [
      {
        suffix: "in0",
        name: "a",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "b",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: true,
      },
    ],
  },
  subtract: {
    label: "Subtract",
    description: "Subtract (integers saturate, floats IEEE)",
    typeCue: "[−, sat]",
    ports: [
      {
        suffix: "in0",
        name: "minuend",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "subtrahend",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: true,
      },
    ],
  },
  saturation: {
    label: "Saturation",
    description: "Clamp to [lower, upper]",
    typeCue: "[clamp]",
    ports: [
      {
        suffix: "in",
        name: "in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: true,
      },
    ],
  },
  cast: {
    label: "Cast",
    description: "Explicit type conversion with saturation",
    typeCue: "[cast, sat]",
    ports: [
      {
        suffix: "in",
        name: "in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "u8",
        direct_feedthrough: true,
      },
    ],
  },
  bool_and: {
    label: "AND",
    description: "Boolean AND",
    typeCue: "[∧, bool]",
    ports: [
      {
        suffix: "in0",
        name: "a",
        direction: "in",
        signal_type: "bool",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "b",
        direction: "in",
        signal_type: "bool",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "bool",
        direct_feedthrough: true,
      },
    ],
  },
  bool_or: {
    label: "OR",
    description: "Boolean OR",
    typeCue: "[∨, bool]",
    ports: [
      {
        suffix: "in0",
        name: "a",
        direction: "in",
        signal_type: "bool",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "b",
        direction: "in",
        signal_type: "bool",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "bool",
        direct_feedthrough: true,
      },
    ],
  },
  bool_not: {
    label: "NOT",
    description: "Boolean NOT",
    typeCue: "[¬, bool]",
    ports: [
      {
        suffix: "in",
        name: "in",
        direction: "in",
        signal_type: "bool",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "bool",
        direct_feedthrough: true,
      },
    ],
  },
  compare: {
    label: "Compare",
    description: "Compare (<, ≤, =, ≠, ≥, >)",
    typeCue: "[cmp → bool]",
    ports: [
      {
        suffix: "in0",
        name: "a",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "b",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "bool",
        direct_feedthrough: true,
      },
    ],
  },
  switch: {
    label: "Switch",
    description: "Conditional select (bool control)",
    typeCue: "[mux]",
    ports: [
      {
        suffix: "ctrl",
        name: "control",
        direction: "in",
        signal_type: "bool",
        direct_feedthrough: true,
      },
      {
        suffix: "in0",
        name: "true_in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "false_in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: true,
      },
    ],
  },
  bitwise_and: {
    label: "Bitwise AND",
    description: "Bitwise AND (integer types)",
    typeCue: "[&, int]",
    ports: [
      {
        suffix: "in0",
        name: "a",
        direction: "in",
        signal_type: "u8",
        direct_feedthrough: true,
      },
      {
        suffix: "in1",
        name: "b",
        direction: "in",
        signal_type: "u8",
        direct_feedthrough: true,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "u8",
        direct_feedthrough: true,
      },
    ],
  },
  unit_delay: {
    label: "Unit Delay",
    description: "Single-tick delay (stateful, breaks cycles)",
    typeCue: "[z⁻¹, state]",
    ports: [
      // direct_feedthrough: false → breaks same-tick algebraic cycles
      {
        suffix: "in",
        name: "in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: false,
      },
      {
        suffix: "out",
        name: "out",
        direction: "out",
        signal_type: "i16",
        direct_feedthrough: false,
      },
    ],
  },
  probe: {
    label: "Probe",
    description: "Scope signal probe (observes, no production I/O)",
    typeCue: "[scope]",
    ports: [
      {
        suffix: "in",
        name: "in",
        direction: "in",
        signal_type: "i16",
        direct_feedthrough: false,
      },
    ],
  },
  ground: lib("Sources & Sinks", "Ground", "Typed zero / false source", "[0]", [], "i16"),
  terminator: lib("Sources & Sinks", "Terminator", "Marks a signal as intentionally unused", "[⊣]", [["in", "i16"]]),
  product: lib("Math", "Product", "Multiply (integers saturate)", "[×, sat]", [["a", "i16"], ["b", "i16"]], "i16"),
  divide: lib("Math", "Divide", "Divide; int: toward zero, x/0 → ±max (0/0 → 0)", "[÷, sat]", [["dividend", "i16"], ["divisor", "i16"]], "i16"),
  gain: lib("Math", "Gain", "Multiply by a constant gain", "[K·u]", [["in", "i16"]], "i16"),
  unary_minus: lib("Math", "Unary Minus", "Negate (−min → max)", "[−u]", [["in", "i16"]], "i16"),
  abs: lib("Math", "Abs", "Absolute value (|min| → max)", "[|u|]", [["in", "i16"]], "i16"),
  sign: lib("Math", "Sign", "−1 / 0 / +1 (NaN passes through)", "[sgn]", [["in", "i16"]], "i16"),
  min_max: lib("Math", "MinMax", "Minimum or maximum of two inputs", "[min/max]", [["a", "i16"], ["b", "i16"]], "i16"),
  modulo: lib("Math", "Modulo", "rem (sign of dividend) or mod (sign of divisor); x%0 → x", "[rem/mod]", [["dividend", "i16"], ["divisor", "i16"]], "i16"),
  rounding: lib("Math", "Rounding", "floor / ceil / round (half away from 0) / fix", "[round]", [["in", "f64"]], "f64"),
  dead_zone: lib("Discontinuities", "Dead Zone", "0 inside [start, end], else u − edge", "[dead zone]", [["in", "i16"]], "i16"),
  saturation_dynamic: lib("Discontinuities", "Saturation Dynamic", "Clamp to input-port bounds", "[clamp ⇅]", [["in", "i16"], ["lower", "i16"], ["upper", "i16"]], "i16"),
  relay: lib("Discontinuities", "Relay", "Hysteresis switch between on/off values", "[relay, state]", [["in", "f64"]], "f64"),
  rate_limiter: lib("Discontinuities", "Rate Limiter", "Limit per-tick rise/fall", "[slew, state]", [["in", "f64"]], "f64"),
  logical: lib("Logic & Bits", "Logical", "AND / OR / XOR / NAND / NOR / XNOR", "[logic, bool]", [["a", "bool"], ["b", "bool"]], "bool"),
  bitwise: lib("Logic & Bits", "Bitwise", "Bitwise AND / OR / XOR / NAND / NOR", "[bits, int]", [["a", "u8"], ["b", "u8"]], "u8"),
  bit_not: lib("Logic & Bits", "Bit NOT", "Bitwise complement", "[~, int]", [["in", "u8"]], "u8"),
  shift: lib("Logic & Bits", "Shift", "Shift by a constant count (left: unsigned only)", "[<< >>]", [["in", "u8"]], "u8"),
  interval: lib("Logic & Bits", "Interval Test", "u within [lower, upper] (open/closed ends)", "[∈, bool]", [["in", "i16"]], "bool"),
  delay: lib("Discrete", "Delay", "N-tick delay (breaks cycles)", "[z⁻ᴺ, state]", [["in", "i16", false]], "i16"),
  detect: lib("Discrete", "Detect", "Change / increase / decrease vs previous input", "[Δ, bool]", [["in", "i16"]], "bool"),
  counter: lib("Discrete", "Counter", "Count on inc, reset to initial, wrap/saturate at limit", "[count, state]", [["inc", "bool"], ["reset", "bool"]], "u8"),
  conditional_hold: lib("Discrete", "Conditional Hold", "hold=true keeps the held value", "[hold, state]", [["in", "i16"], ["hold", "bool"]], "i16"),
  discrete_integrator: lib("Discrete", "Discrete Integrator", "Forward Euler: y=x; x += K·u, limited", "[∑, state]", [["in", "f64", false]], "f64"),
  low_pass: lib("Discrete", "Low-Pass Filter", "y = y₋₁ + α(u − y₋₁)", "[LPF, state]", [["in", "f64"]], "f64"),
  pid: lib("Discrete", "PID", "Parallel PID, clamping anti-windup", "[PID, state]", [["in", "f64"]], "f64"),
  lookup_1d: lib("Lookup", "1-D Lookup", "Linear interpolation, clipped ends", "[LUT]", [["in", "f64"]], "f64"),
};

const CORE_CATEGORY: Partial<Record<BlockKind, Category>> = {
  inport: "Sources & Sinks", outport: "Sources & Sinks", constant: "Sources & Sinks", parameter: "Sources & Sinks",
  probe: "Sources & Sinks", add: "Math", subtract: "Math", cast: "Math", saturation: "Discontinuities",
  bool_and: "Logic & Bits", bool_or: "Logic & Bits", bool_not: "Logic & Bits", compare: "Logic & Bits",
  bitwise_and: "Logic & Bits", switch: "Routing", unit_delay: "Discrete",
};
for (const [k, c] of Object.entries(CORE_CATEGORY)) BLOCK_SPECS[k as BlockKind].category = c;

// ---------------------------------------------------------------------------
// Port construction helpers
// ---------------------------------------------------------------------------

/**
 * Build the port descriptor list for a block of a given kind.
 *
 * `signal_type` override applies to all ports of unit_delay, inport, outport,
 * constant, parameter and probe — the blocks whose types are parameterisable.
 */
export function getPortsForBlock(
  blockId: string,
  kind: BlockKind,
  overrideType?: ScalarType
): PortDescriptor[] {
  const spec = BLOCK_SPECS[kind];
  return spec.ports.map((p) => {
    const resolvedType: ScalarType =
      overrideType !== undefined &&
      ["inport", "outport", "constant", "parameter", "unit_delay", "probe", "ground", "terminator", "delay"].includes(kind)
        ? overrideType
        : p.signal_type;
    return {
      id: `${blockId}:${p.name}`,
      name: p.name,
      direction: p.direction,
      signal_type: resolvedType,
      direct_feedthrough: p.direct_feedthrough,
    };
  });
}

export const CATEGORIES: Category[] = ["Sources & Sinks", "Math", "Discontinuities", "Logic & Bits", "Routing", "Discrete", "Lookup"];

/** Palette order: by category, then declaration order. */
export const P1_PALETTE_ORDER: BlockKind[] = CATEGORIES.flatMap((c) =>
  (Object.keys(BLOCK_SPECS) as BlockKind[]).filter((k) => BLOCK_SPECS[k].category === c)
);

// ---------------------------------------------------------------------------
// Type picker groups
// ---------------------------------------------------------------------------

/** Ports (by name) that share one user-selectable type, and the types allowed. */
export interface TypeGroup {
  label: string;
  ports: string[];
  allowed: readonly ScalarType[];
}

const NUMERIC = SCALAR_TYPES.filter((t) => t !== "bool");
const INTEGER = NUMERIC.filter((t) => t[0] !== "f");
const SIGNED = NUMERIC.filter((t) => t[0] !== "u");
const FLOAT = NUMERIC.filter((t) => t[0] === "f");

/** Type picker groups per block kind (bool_* blocks are fixed to bool). */
export function typeGroups(kind: BlockKind): TypeGroup[] {
  const all = (allowed: readonly ScalarType[]): TypeGroup[] => [
    { label: "type", ports: BLOCK_SPECS[kind].ports.map((p) => p.name), allowed },
  ];
  switch (kind) {
    case "add":
    case "subtract":
    case "saturation":
    case "product":
    case "divide":
    case "gain":
    case "min_max":
    case "dead_zone":
    case "saturation_dynamic":
    case "relay":
      return all(NUMERIC);
    case "unary_minus":
    case "abs":
    case "sign":
      return all(SIGNED);
    case "bitwise_and":
    case "modulo":
    case "bitwise":
    case "bit_not":
    case "shift":
      return all(INTEGER);
    case "rounding":
    case "rate_limiter":
    case "discrete_integrator":
    case "low_pass":
    case "pid":
    case "lookup_1d":
      return all(FLOAT);
    case "interval":
      return [{ label: "type", ports: ["in"], allowed: NUMERIC }];
    case "detect":
      return [{ label: "type", ports: ["in"], allowed: SCALAR_TYPES }];
    case "counter":
      return [{ label: "type", ports: ["out"], allowed: INTEGER }];
    case "conditional_hold":
      return [{ label: "type", ports: ["in", "out"], allowed: SCALAR_TYPES }];
    case "logical":
      return [];
    case "cast":
      return [
        { label: "in", ports: ["in"], allowed: NUMERIC },
        { label: "out", ports: ["out"], allowed: NUMERIC },
      ];
    case "compare":
      return [{ label: "type", ports: ["a", "b"], allowed: SCALAR_TYPES }];
    case "switch":
      return [{ label: "type", ports: ["true_in", "false_in", "out"], allowed: SCALAR_TYPES }];
    case "bool_and":
    case "bool_or":
    case "bool_not":
      return [];
    default:
      return all(SCALAR_TYPES);
  }
}

// ---------------------------------------------------------------------------
// Block parameters (property inspector)
// ---------------------------------------------------------------------------

/**
 * One editable block parameter.
 * - `value`: a number or bool typed like port `port` (default "out");
 * - `count`: a non-negative integer; `flag`: bool; `choice`: one of `options`;
 * - `list`: comma-separated numbers (stored as a JSON array); `text`: string.
 */
export type ParamField =
  | { key: string; label: string; kind: "value"; port?: string; default: number }
  | { key: string; label: string; kind: "count"; default: number }
  | { key: string; label: string; kind: "flag"; default: boolean }
  | { key: string; label: string; kind: "choice"; options: string[]; default: string }
  | { key: string; label: string; kind: "list"; default: number[] }
  | { key: string; label: string; kind: "text"; default: string };

const v = (key: string, label: string, d: number, port?: string): ParamField => ({ key, label, kind: "value", default: d, port });
const ch = (key: string, label: string, options: string[]): ParamField => ({ key, label, kind: "choice", options, default: options[0] });
const fl = (key: string, label: string, d: boolean): ParamField => ({ key, label, kind: "flag", default: d });
const init = v("initial_value", "Initial value", 0);

/** Editable parameters per kind; Rust `library.rs` applies the same defaults. */
export const BLOCK_PARAMS: Partial<Record<BlockKind, ParamField[]>> = {
  constant: [v("value", "Value", 0)],
  parameter: [{ key: "param_id", label: "Dictionary entry ID", kind: "text", default: "" }],
  saturation: [v("lower", "Lower limit", 0), v("upper", "Upper limit", 100)],
  compare: [ch("op", "Operator", [">=", ">", "<=", "<", "==", "!="])],
  unit_delay: [init],
  gain: [v("gain", "Gain", 1)],
  min_max: [ch("op", "Function", ["min", "max"])],
  dead_zone: [v("start", "Start of dead zone (≤ 0)", -1), v("end", "End of dead zone (≥ 0)", 1)],
  modulo: [ch("op", "Function", ["rem", "mod"])],
  rounding: [ch("op", "Function", ["round", "floor", "ceil", "fix"])],
  logical: [ch("op", "Operator", ["and", "or", "xor", "nand", "nor", "xnor"])],
  bitwise: [ch("op", "Operator", ["and", "or", "xor", "nand", "nor"])],
  shift: [ch("direction", "Direction", ["right", "left"]), { key: "count", label: "Bits", kind: "count", default: 1 }],
  interval: [v("lower", "Lower limit", 0, "in"), v("upper", "Upper limit", 1, "in"), fl("lower_closed", "Lower closed (≥)", true), fl("upper_closed", "Upper closed (≤)", true)],
  delay: [{ key: "length", label: "Length (ticks, 1–64)", kind: "count", default: 2 }, init],
  detect: [ch("mode", "Detect", ["change", "increase", "decrease"]), v("initial_value", "Previous input at tick 0", 0, "in")],
  counter: [v("limit", "Limit", 10), init, ch("on_limit", "At limit", ["wrap", "saturate"])],
  relay: [v("on_point", "Switch-on point", 1), v("off_point", "Switch-off point", 0), v("on_value", "Output when on", 1), v("off_value", "Output when off", 0), fl("initial_on", "Initially on", false)],
  rate_limiter: [v("rising", "Rising limit per tick (≥ 0)", 1), v("falling", "Falling limit per tick (≤ 0)", -1), init],
  discrete_integrator: [v("gain", "Gain K (per tick)", 1), v("lower", "Lower limit", -1e6), v("upper", "Upper limit", 1e6), init],
  low_pass: [v("alpha", "Alpha (0 < α ≤ 1)", 0.5), init],
  conditional_hold: [init],
  pid: [v("kp", "Kp", 1), v("ki", "Ki (per tick)", 0), v("kd", "Kd (per tick)", 0), v("lower", "Output lower limit", -1e6), v("upper", "Output upper limit", 1e6)],
  lookup_1d: [{ key: "breakpoints", label: "Breakpoints (increasing)", kind: "list", default: [0, 1] }, { key: "table", label: "Table values", kind: "list", default: [0, 1] }],
};

/** Port type a `value` field is typed by. */
export function fieldType(f: ParamField, ports: PortDescriptor[]): ScalarType | undefined {
  if (f.kind !== "value") return undefined;
  return ports.find((p) => p.name === (f.port ?? "out"))?.signal_type;
}

/** `v` coerced to a `value` field of type `t` (bool ↔ number). */
export function coerceValue(v: unknown, t: ScalarType | undefined): unknown {
  if (t === "bool") return typeof v === "boolean" ? v : Number(v) !== 0;
  return typeof v === "boolean" ? (v ? 1 : 0) : v;
}

/** Default parameters for a new block whose ports are `ports`. */
export function defaultParams(kind: BlockKind, ports: PortDescriptor[]): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const f of BLOCK_PARAMS[kind] ?? []) {
    if (f.kind === "text") continue; // e.g. param_id: the user must pick one
    out[f.key] = f.kind === "value" ? coerceValue(f.default, fieldType(f, ports)) : f.default;
  }
  return out;
}
