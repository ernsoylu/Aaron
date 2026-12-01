/**
 * Connection validation and diagram-level cycle detection — T09.
 *
 * Requirements: ARN-EDIT-002, ARN-GRAPH-002, ARN-GRAPH-002.02,
 *               ARN-BLOCK-001.13.
 * Fixture: F08 graph-and-edit.
 */

import type { Block, Connection as PortConnection } from "../schema/types";

// ---------------------------------------------------------------------------
// Connection validation
// ---------------------------------------------------------------------------

export type ValidationResult =
  | { valid: true }
  | { valid: false; reason: string };

/**
 * Validate a proposed connection between two ports (by full port ID).
 *
 * Port IDs follow the convention `${blockId}:${portSuffix}`.
 *
 * Rules:
 * - `fromPortId` must be an output port.
 * - `toPortId` must be an input port.
 * - Signal types must match (ARN-EDIT-002).
 * - Target input must not already have a writer (single-writer rule).
 * - Self-connections are forbidden.
 */
export function validateConnection(
  fromPortId: string,
  toPortId: string,
  blocks: Block[],
  connections: PortConnection[]
): ValidationResult {
  // Build lookup: portId → {block, port}
  const portLookup = new Map<string, { block: Block; portIdx: number }>();
  for (const block of blocks) {
    for (let i = 0; i < block.ports.length; i++) {
      portLookup.set(block.ports[i].id, { block, portIdx: i });
    }
  }

  const fromEntry = portLookup.get(fromPortId);
  const toEntry = portLookup.get(toPortId);

  if (!fromEntry) {
    return { valid: false, reason: `Source port "${fromPortId}" not found` };
  }
  if (!toEntry) {
    return { valid: false, reason: `Target port "${toPortId}" not found` };
  }

  const fromPort = fromEntry.block.ports[fromEntry.portIdx];
  const toPort = toEntry.block.ports[toEntry.portIdx];

  if (fromPort.direction !== "out") {
    return {
      valid: false,
      reason: `Port "${fromPort.name}" is an input, not an output — connections go from output to input`,
    };
  }
  if (toPort.direction !== "in") {
    return {
      valid: false,
      reason: `Port "${toPort.name}" is an output, not an input — connections go from output to input`,
    };
  }

  if (fromEntry.block.id === toEntry.block.id) {
    return { valid: false, reason: "Cannot connect a block to itself" };
  }

  if (fromPort.signal_type !== toPort.signal_type) {
    return {
      valid: false,
      reason: `Type mismatch: source "${fromPort.name}" is ${fromPort.signal_type}, target "${toPort.name}" is ${toPort.signal_type}`,
    };
  }

  const existingWriter = connections.find((c) => c.to_port === toPortId);
  if (existingWriter) {
    return {
      valid: false,
      reason: `Port "${toPort.name}" already has a writer (single-writer rule)`,
    };
  }

  const duplicate = connections.find(
    (c) => c.from_port === fromPortId && c.to_port === toPortId
  );
  if (duplicate) {
    return { valid: false, reason: "Connection already exists" };
  }

  return { valid: true };
}

// ---------------------------------------------------------------------------
// Diagram diagnostics
// ---------------------------------------------------------------------------

export interface DiagnosticEntry {
  id: string;
  code: string;
  severity: "error" | "warning";
  message: string;
  block_ids: string[];
  /** Ordered alternating [out_port, in_port, out_port, in_port, …] forming the cycle. */
  port_path?: string[];
}

/**
 * Run full diagram validation and return all diagnostics.
 *
 * Checks:
 * 1. Algebraic feedthrough cycles (ARN-GRAPH-002, ARN-GRAPH-002.02).
 * 2. Unconnected required inputs (warning only).
 */
export function validateDiagram(
  blocks: Block[],
  connections: PortConnection[]
): DiagnosticEntry[] {
  if (blocks.length === 0) return [];

  const diagnostics: DiagnosticEntry[] = [];

  // ── Build lookup tables ──────────────────────────────────────────────────
  const portToBlock = new Map<string, Block>();
  for (const block of blocks) {
    for (const port of block.ports) {
      portToBlock.set(port.id, block);
    }
  }

  // ── Build block-level feedthrough adjacency ──────────────────────────────
  // Edge: srcBlock → dstBlock exists if there is a connection from an output
  // of srcBlock to an input of dstBlock where that input has direct_feedthrough.
  interface FeedEdge {
    toBlockId: string;
    fromPortId: string;
    toPortId: string;
  }
  const adj = new Map<string, FeedEdge[]>();
  for (const block of blocks) adj.set(block.id, []);

  for (const conn of connections) {
    const srcBlock = portToBlock.get(conn.from_port);
    const dstBlock = portToBlock.get(conn.to_port);
    if (!srcBlock || !dstBlock) continue;

    const dstPort = dstBlock.ports.find((p) => p.id === conn.to_port);
    if (dstPort?.direct_feedthrough) {
      adj.get(srcBlock.id)?.push({
        toBlockId: dstBlock.id,
        fromPortId: conn.from_port,
        toPortId: conn.to_port,
      });
    }
  }

  // ── DFS cycle detection ──────────────────────────────────────────────────
  type Color = "white" | "gray" | "black";
  const color = new Map<string, Color>();
  for (const block of blocks) color.set(block.id, "white");

  interface StackEntry {
    blockId: string;
    fromPortId: string;
    toPortId: string;
  }
  const stack: StackEntry[] = [];
  let foundCycle = false;

  function dfs(blockId: string): void {
    if (foundCycle) return;
    color.set(blockId, "gray");

    for (const { toBlockId, fromPortId, toPortId } of adj.get(blockId) ?? []) {
      if (foundCycle) return;

      if (color.get(toBlockId) === "gray") {
        // Cycle detected — build the port path.
        const cycleStartIdx = stack.findIndex((e) => e.blockId === toBlockId);
        const portPath: string[] = [];

        for (let i = cycleStartIdx + 1; i < stack.length; i++) {
          portPath.push(stack[i].fromPortId);
          portPath.push(stack[i].toPortId);
        }
        // Closing edge
        portPath.push(fromPortId);
        portPath.push(toPortId);

        const blockIds = new Set<string>();
        for (const pid of portPath) {
          const b = portToBlock.get(pid);
          if (b) blockIds.add(b.id);
        }

        diagnostics.push({
          id: `cycle-${toBlockId}`,
          code: "ALGEBRAIC_CYCLE",
          severity: "error",
          message: `Algebraic cycle: ${portPath.join(" → ")}`,
          block_ids: Array.from(blockIds),
          port_path: portPath,
        });
        foundCycle = true;
        return;
      }

      if (color.get(toBlockId) === "white") {
        stack.push({ blockId: toBlockId, fromPortId, toPortId });
        dfs(toBlockId);
        stack.pop();
      }
    }

    color.set(blockId, "black");
  }

  for (const block of blocks) {
    if (!foundCycle && color.get(block.id) === "white") {
      stack.length = 0;
      stack.push({ blockId: block.id, fromPortId: "", toPortId: "" });
      dfs(block.id);
    }
  }

  // ── Missing required inputs (warning) ───────────────────────────────────
  const connectedInputs = new Set(connections.map((c) => c.to_port));
  for (const block of blocks) {
    for (const port of block.ports) {
      if (port.direction === "in" && !connectedInputs.has(port.id)) {
        // Probe inputs are optional; skip them
        if (block.kind === "probe") continue;
        diagnostics.push({
          id: `missing-${port.id}`,
          code: "MISSING_INPUT",
          severity: "warning",
          message: `Block "${block.name}": input "${port.name}" (${port.signal_type}) is not connected`,
          block_ids: [block.id],
        });
      }
    }
  }

  return diagnostics;
}
