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

import React from "react";
import { Handle, Position, type NodeProps } from "reactflow";
import type { Block } from "../schema/types";
import { BLOCK_SPECS } from "./blockDefs";

// ---------------------------------------------------------------------------
// Data type for custom node data payload
// ---------------------------------------------------------------------------

export interface BlockNodeData {
  block: Block;
  highlighted?: boolean; // From block search
  hasError?: boolean; // Has at least one error diagnostic
}

// ---------------------------------------------------------------------------
// Handle colour by signal type (also labelled textually — ARN-WORK-001.06)
// ---------------------------------------------------------------------------

const SIGNAL_COLOR: Record<string, string> = {
  bool: "#74c0fc", // blue-3
  i16: "#a9e34b", // lime-4
  u8: "#ffa94d", // orange-4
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
  const { block, highlighted, hasError } = data;
  const spec = BLOCK_SPECS[block.kind];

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
