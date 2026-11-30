/**
 * Custom ReactFlow node for P1 block diagram blocks — T09.
 *
 * Requirements: ARN-EDIT-001, ARN-WORK-001, ARN-WORK-002, ARN-BLOCK-001.
 * Fixture: F08, F15.
 *
 * Accessibility:
 * - ARIA role="group" with aria-label on each node.
 * - Each handle carries aria-label and title for type/rate cues.
 * - Non-colour type cue text rendered via data-testid=block-type-cue-*.
 */

import React, { createContext, useContext } from "react";
import { Handle, Position, type NodeProps } from "reactflow";
import type { Block, ScalarType } from "../schema/types";
import { BLOCK_SPECS, typeGroups } from "./blockDefs";

/** Set the type of a block's type group (see `typeGroups`). Provided by the editor. */
export const SetBlockTypeContext = createContext<
  (blockId: string, group: number, type: ScalarType) => void
>(() => {});

// ---------------------------------------------------------------------------
// Data type for custom node data payload
// ---------------------------------------------------------------------------

export interface BlockNodeData {
  block: Block;
  highlighted?: boolean; // From block search
  hasError?: boolean; // Has at least one error diagnostic
  linked?: boolean; // Implements at least one requirement
}

// ---------------------------------------------------------------------------
// Handle colour by signal type (also labelled textually — ARN-WORK-001.06)
// ---------------------------------------------------------------------------

const SIGNAL_COLOR: Record<string, string> = {
  bool: "#74c0fc", // blue-3
  i8: "#c0eb75", // lime-3
  i16: "#a9e34b", // lime-4
  i32: "#82c91e", // lime-6
  i64: "#5c940d", // lime-9
  u8: "#ffa94d", // orange-4
  u16: "#ff922b", // orange-5
  u32: "#f76707", // orange-7
  u64: "#d9480f", // orange-9
  f32: "#da77f2", // grape-4
  f64: "#ae3ec9", // grape-7
};

function signalColor(type: string): string {
  return SIGNAL_COLOR[type] ?? "#ced4da";
}

// ---------------------------------------------------------------------------
// BlockNode component
// ---------------------------------------------------------------------------

export function BlockNode({
  data,
  selected,
}: NodeProps<BlockNodeData>): React.ReactElement {
  const { block, highlighted, hasError, linked } = data;
  const spec = BLOCK_SPECS[block.kind];
  const setBlockType = useContext(SetBlockTypeContext);
  const groups = typeGroups(block.kind);

  const inputPorts = block.ports.filter((p) => p.direction === "in");
  const outputPorts = block.ports.filter((p) => p.direction === "out");

  const borderColor = hasError
    ? "#f03e3e"
    : selected
    ? "#228be6"
    : highlighted
    ? "#fab005"
    : "#dee2e6";

  const nodeStyle: React.CSSProperties = {
    background: "#ffffff",
    border: `2px solid ${borderColor}`,
    borderRadius: 6,
    padding: "6px 10px",
    minWidth: 120,
    maxWidth: 180,
    fontFamily: "system-ui, sans-serif",
    fontSize: 11,
    position: "relative",
    cursor: "default",
  };

  return (
    <div
      style={nodeStyle}
      data-testid={`block-node-${block.id}`}
      data-block-id={block.id}
      data-block-kind={block.kind}
      data-block-name={block.name}
      aria-label={`${spec.label} block: ${block.name}. ${spec.typeCue}`}
      role="group"
    >
      {linked && (
        <span
          title="Linked to a requirement"
          data-testid={`req-badge-${block.id}`}
          style={{ position: "absolute", top: -8, right: -8, background: "#7048e8", color: "#fff", borderRadius: 8, fontSize: 9, fontWeight: 700, padding: "0 4px", lineHeight: "14px" }}
        >
          R
        </span>
      )}
      {/* Input handles — left side */}
      {inputPorts.map((port, idx) => (
        <Handle
          key={port.id}
          type="target"
          position={Position.Left}
          id={port.name}
          style={{
            top: `${((idx + 1) / (inputPorts.length + 1)) * 100}%`,
            background: signalColor(port.signal_type),
            width: 10,
            height: 10,
            border: "1px solid #868e96",
          }}
          data-port-id={`${block.id}:${port.name}`}
          data-port-type={port.signal_type}
          data-port-direction="in"
          aria-label={`Input ${port.name}: ${port.signal_type}`}
          title={`in: ${port.name} [${port.signal_type}]`}
        />
      ))}

      {/* Block body */}
      <div style={{ textAlign: "center" }}>
        <div
          style={{
            fontWeight: 700,
            fontSize: 12,
            color: "#212529",
            userSelect: "none",
          }}
        >
          {spec.label}
        </div>
        <div
          style={{ color: "#6c757d", fontSize: 10, marginTop: 1 }}
          data-testid={`block-name-${block.id}`}
        >
          {block.name}
        </div>
        {/* Non-colour type/rate cue — ARN-WORK-001.06, F15 */}
        <div
          style={{
            color: "#495057",
            fontSize: 9,
            marginTop: 2,
            fontStyle: "italic",
          }}
          data-testid={`block-type-cue-${block.id}`}
          aria-label={`Type: ${spec.typeCue}`}
        >
          {spec.typeCue}
        </div>
        {groups.map((g, gi) => {
          const current = block.ports.find((p) => p.name === g.ports[0])?.signal_type;
          return (
            <label key={g.label} style={{ display: "block", fontSize: 9, marginTop: 2 }}>
              {groups.length > 1 ? `${g.label} ` : ""}
              <select
                className="nodrag"
                value={current}
                onChange={(e) => setBlockType(block.id, gi, e.target.value as ScalarType)}
                data-testid={`block-type-select-${block.id}-${g.label}`}
                aria-label={`${block.name} ${g.label} type`}
                style={{ fontSize: 9 }}
              >
                {g.allowed.map((t) => (
                  <option key={t} value={t}>
                    {t}
                  </option>
                ))}
              </select>
            </label>
          );
        })}
      </div>

      {/* Output handles — right side */}
      {outputPorts.map((port, idx) => (
        <Handle
          key={port.id}
          type="source"
          position={Position.Right}
          id={port.name}
          style={{
            top: `${((idx + 1) / (outputPorts.length + 1)) * 100}%`,
            background: signalColor(port.signal_type),
            width: 10,
            height: 10,
            border: "1px solid #868e96",
          }}
          data-port-id={`${block.id}:${port.name}`}
          data-port-type={port.signal_type}
          data-port-direction="out"
          aria-label={`Output ${port.name}: ${port.signal_type}`}
          title={`out: ${port.name} [${port.signal_type}]`}
        />
      ))}
    </div>
  );
}

/** Node type registry for ReactFlow. */
export const nodeTypes = { blockNode: BlockNode };
