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
  description: string;
  /** Non-colour type/rate cue text shown on the node (ARN-WORK-001.06, F15). */
  typeCue: string;
  ports: PortSpec[];
}

// ---------------------------------------------------------------------------
// Block specifications
// ---------------------------------------------------------------------------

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
    description: "Compare (≥, ≤, ≠)",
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
};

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
      ["inport", "outport", "constant", "parameter", "unit_delay", "probe"].includes(kind)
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

/** Ordered list of P1 block kinds as displayed in the palette. */
export const P1_PALETTE_ORDER: BlockKind[] = [
  "inport",
  "outport",
  "constant",
  "parameter",
  "add",
  "subtract",
  "saturation",
  "cast",
  "bool_and",
  "bool_or",
  "bool_not",
  "compare",
  "switch",
  "bitwise_and",
  "unit_delay",
  "probe",
];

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

/** Type picker groups per block kind (bool_* blocks are fixed to bool). */
export function typeGroups(kind: BlockKind): TypeGroup[] {
  const all = (allowed: readonly ScalarType[]): TypeGroup[] => [
    { label: "type", ports: BLOCK_SPECS[kind].ports.map((p) => p.name), allowed },
  ];
  switch (kind) {
    case "add":
    case "subtract":
    case "saturation":
      return all(NUMERIC);
    case "bitwise_and":
      return all(INTEGER);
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
