/**
 * Block property inspector: name and per-kind parameters (BLOCK_PARAMS).
 *
 * Only syntax is checked here (numbers, integers, lists); semantic rules
 * (ranges, ordering, type fit) come from the Rust validator via diagnostics.
 */

import React, { useState, type ReactElement } from "react";
import { Button, Checkbox, Group, NativeSelect, Stack, Text, TextInput } from "@mantine/core";
import type { Block } from "../schema/types";
import { BLOCK_PARAMS, BLOCK_SPECS, fieldType, type ParamField } from "./blockDefs";

type Draft = Record<string, string | boolean>;

function toDraft(block: Block, fields: ParamField[]): Draft {
  const d: Draft = { name: block.name };
  for (const f of fields) {
    const v = block.parameters[f.key] ?? f.default;
    d[f.key] = typeof v === "boolean" ? v : Array.isArray(v) ? v.join(", ") : String(v);
  }
  return d;
}

/** Parse the draft; returns parameters or an error message. */
function parse(block: Block, fields: ParamField[], d: Draft): Record<string, unknown> | string {
  const out: Record<string, unknown> = { ...block.parameters };
  for (const f of fields) {
    const raw = d[f.key];
    if (typeof raw === "boolean" || f.kind === "choice" || f.kind === "text") {
      out[f.key] = raw;
      continue;
    }
    if (f.kind === "list") {
      const nums = raw.split(",").map((s) => s.trim()).filter(Boolean).map(Number);
      if (nums.some((n) => !Number.isFinite(n))) return `${f.label}: enter comma-separated numbers`;
      out[f.key] = nums;
      continue;
    }
    const n = Number(raw.trim());
    if (raw.trim() === "" || !Number.isFinite(n)) return `${f.label}: enter a finite number`;
    if (f.kind === "count" && !(Number.isInteger(n) && n >= 0)) return `${f.label}: enter a whole number ≥ 0`;
    out[f.key] = n;
  }
  return out;
}

interface Props {
  block: Block;
  /** Apply a new name and parameters; returns false if the block is gone. */
  onApply(name: string, parameters: Record<string, unknown>): boolean;
  /** "ribbon": one horizontal row for the contextual Block tab. */
  layout?: "panel" | "ribbon";
  /** Extra field controls, keyed by parameter (e.g. a dictionary picker for param_id). */
  fieldOverride?: Partial<Record<string, (value: string, set: (v: string) => void) => ReactElement>>;
}

export function BlockInspector({ block, onApply, layout = "panel", fieldOverride }: Props): ReactElement {
  const fields = BLOCK_PARAMS[block.kind] ?? [];
  const spec = BLOCK_SPECS[block.kind];
  const [draft, setDraft] = useState<Draft>(() => toDraft(block, fields));
  const [error, setError] = useState<string | null>(null);
  const set = (key: string, v: string | boolean) => { setDraft((d) => ({ ...d, [key]: v })); setError(null); };

  function apply() {
    const name = String(draft.name).trim();
    if (!name) return setError("Name must not be empty");
    const params = parse(block, fields, draft);
    if (typeof params === "string") return setError(params);
    if (!onApply(name, params)) setError("Block no longer exists");
  }

  const row = layout === "ribbon";
  const Fields = row ? Group : Stack;
  const fieldStyle = row ? { width: 130 } : undefined;
  const controls = (
    <>
      <TextInput size="xs" label="Name" value={String(draft.name)} onChange={(e) => set("name", e.currentTarget.value)} data-testid="inspector-name" style={fieldStyle} />
      {fields.map((f) => {
        const id = `inspector-param-${f.key}`;
        const v = draft[f.key];
        const custom = fieldOverride?.[f.key];
        if (custom) return <React.Fragment key={f.key}>{custom(String(v), (x) => set(f.key, x))}</React.Fragment>;
        if (f.kind === "flag" || (f.kind === "value" && fieldType(f, block.ports) === "bool")) {
          return <Checkbox key={f.key} size="xs" label={f.label} checked={v === true || v === "true"} onChange={(e) => set(f.key, e.currentTarget.checked)} data-testid={id} />;
        }
        if (f.kind === "choice") {
          return <NativeSelect key={f.key} size="xs" label={f.label} data={f.options} value={String(v)} onChange={(e) => set(f.key, e.currentTarget.value)} data-testid={id} style={fieldStyle} />;
        }
        return <TextInput key={f.key} size="xs" label={f.label} value={String(v)} onChange={(e) => set(f.key, e.currentTarget.value)} data-testid={id} style={fieldStyle} />;
      })}
      <Button size="xs" type="submit" data-testid="inspector-apply">Apply</Button>
    </>
  );

  return (
    <Stack gap={4} role="group" aria-label={`${spec.label} block properties`} data-testid="block-inspector">
      {!row && <Text size="sm" fw={700}>{spec.label}</Text>}
      {!row && <Text size="xs" c="dimmed">{spec.description}</Text>}
      {!row && (
        <Text size="xs" c="dimmed" data-testid="inspector-ports">
          {block.ports.map((p) => `${p.direction === "in" ? "→" : "←"}${p.name}: ${p.signal_type}`).join("  ")}
        </Text>
      )}
      <form onSubmit={(e) => { e.preventDefault(); apply(); }}>
        <Fields gap={row ? "xs" : 4} {...(row ? { wrap: "nowrap" as const, align: "flex-end" } : {})}>
          {row && <Text size="xs" fw={700} style={{ alignSelf: "center" }}>{spec.label}</Text>}
          {controls}
        </Fields>
      </form>
      {error && <Text size="xs" c="red" role="alert" data-testid="inspector-error">{error}</Text>}
    </Stack>
  );
}
