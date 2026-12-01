/**
 * Data dictionary editor (`.dd`): a grid of design-data entries, modelled on
 * the Simulink Data Dictionary / Model Explorer. Parameter blocks reference an
 * entry by its `id` (`param_id`); the entry's value is the calibration value
 * used by simulation and tests.
 */

import React, { useMemo, useState, type ReactElement } from "react";
import { ActionIcon, Badge, Button, Checkbox, Group, NativeSelect, Popover, Stack, Table, Text, TextInput, Tooltip } from "@mantine/core";
import { SCALAR_TYPES, type DictionaryEntry, type ScalarType } from "../schema/types";
import { parseModelFile, type Project } from "../project/project";
import { isCIdent, parseValue, showValue } from "./values";
import { useUndo } from "./useUndo";

type EntryClass = NonNullable<DictionaryEntry["class"]>;
const CLASSES: EntryClass[] = ["parameter", "signal", "constant"];

/** Every dictionary entry in the project, with the file it lives in. */
export function projectEntries(p: Project): { path: string; entry: DictionaryEntry }[] {
  return p.proj.files
    .filter((f) => f.kind === "dictionary")
    .flatMap((f) => {
      try {
        const doc = JSON.parse(p.contents[f.path] ?? "{}") as { entries?: DictionaryEntry[] };
        return (doc.entries ?? []).map((entry) => ({ path: f.path, entry }));
      } catch {
        return [];
      }
    });
}

/** Calibration values (entry id → value) from the project's dictionaries. */
export function dictionaryCalibration(p: Project): Record<string, number | boolean> {
  const cal: Record<string, number | boolean> = {};
  for (const { entry } of projectEntries(p)) if (entry.initial_value !== undefined) cal[entry.id] = entry.initial_value;
  return cal;
}

/** Parameter blocks (model path, block) whose `param_id` is `entryId`. */
export function whereUsed(p: Project, entryId: string): { model: string; blockId: string; blockName: string }[] {
  return p.proj.files
    .filter((f) => f.kind === "model")
    .flatMap((f) => {
      try {
        return parseModelFile(p.contents[f.path])
          .model.blocks.filter((b) => b.kind === "parameter" && b.parameters.param_id === entryId)
          .map((b) => ({ model: f.path, blockId: b.id, blockName: b.name }));
      } catch {
        return [];
      }
    });
}

// ─── Editing model: every cell is text until it parses ─────────────────────

interface Row {
  id: string;
  name: string;
  cls: EntryClass;
  type: ScalarType;
  value: string;
  min: string;
  max: string;
  units: string;
  description: string;
  tunable: boolean;
  c_symbol: string;
}

const toRow = (e: DictionaryEntry): Row => ({
  id: e.id,
  name: e.name,
  cls: e.class ?? "parameter",
  type: e.signal_type,
  value: showValue(e.initial_value),
  min: showValue(e.min),
  max: showValue(e.max),
  units: e.units ?? "",
  description: e.description ?? "",
  tunable: e.tunable ?? false,
  c_symbol: e.c_symbol ?? "",
});

type RowErrors = Partial<Record<keyof Row, string>>;

/** Validate `r`; `taken` holds names used by other entries in the project. */
function check(r: Row, taken: Set<string>): { errors: RowErrors; entry: DictionaryEntry | null } {
  const errors: RowErrors = {};
  if (!isCIdent(r.name)) errors.name = "must be a C identifier";
  else if (taken.has(r.name)) errors.name = "name already used in this project";
  const num = (key: "min" | "max") => {
    if (r[key].trim() === "") return undefined;
    const p = parseValue(r[key], r.type === "bool" ? "f64" : r.type);
    if (!p.ok) errors[key] = p.error;
    return p.ok ? (p.value as number) : undefined;
  };
  const min = r.type === "bool" ? undefined : num("min");
  const max = r.type === "bool" ? undefined : num("max");
  if (min !== undefined && max !== undefined && min > max) errors.max = "max must be ≥ min";
  let value: number | boolean | undefined;
  if (r.value.trim() === "") {
    if (r.cls !== "signal") errors.value = "a parameter or constant needs a value";
  } else {
    const p = parseValue(r.value, r.type);
    if (!p.ok) errors.value = p.error;
    else {
      value = p.value;
      if (typeof value === "number" && ((min !== undefined && value < min) || (max !== undefined && value > max)))
        errors.value = "outside [min, max]";
    }
  }
  if (r.c_symbol && !isCIdent(r.c_symbol)) errors.c_symbol = "must be a C identifier";
  // Range problems are flagged but still saved; syntax problems are not saved.
  const blocking = (["name", "value", "min", "max", "c_symbol"] as const).some(
    (k) => errors[k] && !(k === "value" && errors.value === "outside [min, max]")
  );
  const entry: DictionaryEntry = {
    id: r.id,
    name: r.name,
    signal_type: r.type,
    class: r.cls,
    ...(value !== undefined ? { initial_value: value } : {}),
    ...(min !== undefined ? { min } : {}),
    ...(max !== undefined ? { max } : {}),
    ...(r.units ? { units: r.units } : {}),
    ...(r.description ? { description: r.description } : {}),
    tunable: r.tunable,
    ...(r.c_symbol ? { c_symbol: r.c_symbol } : {}),
  };
  return { errors, entry: blocking ? null : entry };
}

// ─── Component ──────────────────────────────────────────────────────────────

interface Props {
  path: string;
  text: string;
  project: Project;
  onSave(text: string): void;
  /** Open a model and select a block (Where used). */
  onReveal(model: string, blockId: string): void;
}

export function DictionaryEditor({ path, text, project, onSave, onReveal }: Props): ReactElement {
  const [doc] = useState(() => JSON.parse(text) as { entries: DictionaryEntry[] } & Record<string, unknown>);
  const [rows, setRows] = useState<Row[]>(() => doc.entries.map(toRow));
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState<string>("Saved");
  const [undoBar, offerUndo] = useUndo();

  // Names used by entries in the project's other dictionary files.
  const otherNames = useMemo(
    () => new Set(projectEntries(project).filter((e) => e.path !== path).map((e) => e.entry.name)),
    [project, path]
  );
  const checked = rows.map((r, i) => {
    const taken = new Set([...otherNames, ...rows.filter((_, j) => j !== i).map((x) => x.name)]);
    return check(r, taken);
  });

  function update(next: Row[]) {
    setRows(next);
    const results = next.map((r, i) => check(r, new Set([...otherNames, ...next.filter((_, j) => j !== i).map((x) => x.name)])));
    if (results.every((x) => x.entry)) {
      onSave(JSON.stringify({ ...doc, entries: results.map((x) => x.entry) }, null, 2) + "\n");
      setStatus("Saved");
    } else {
      setStatus("Not saved — fix the highlighted cells");
    }
  }
  const set = (i: number, patch: Partial<Row>) => update(rows.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  const add = (base?: Row) => {
    let n = rows.length + 1;
    const names = new Set([...otherNames, ...rows.map((r) => r.name)]);
    while (names.has(`${base ? base.name + "_copy" : "param"}${n}`)) n++;
    const name = `${base ? base.name + "_copy" : "param"}${n}`;
    update([
      ...rows,
      { ...(base ?? { cls: "parameter", type: "f32", value: "0", min: "", max: "", units: "", description: "", tunable: true, c_symbol: "" }), id: `dd-${Date.now().toString(36)}-${n}`, name } as Row,
    ]);
  };

  const q = filter.trim().toLowerCase();
  const visible = rows.map((r, i) => ({ r, i })).filter(({ r }) => !q || `${r.name} ${r.description} ${r.units}`.toLowerCase().includes(q));
  const cell = (i: number, key: keyof Row, w: number, placeholder = "") => (
    <TextInput
      size="xs"
      value={String(rows[i][key])}
      placeholder={placeholder}
      onChange={(e) => set(i, { [key]: e.currentTarget.value } as Partial<Row>)}
      error={checked[i].errors[key] ? true : undefined}
      title={checked[i].errors[key]}
      aria-label={`${rows[i].name} ${key}`}
      data-testid={`dd-${key}-${i}`}
      style={{ width: w }}
    />
  );

  return (
    <Stack p="xs" gap="xs" style={{ height: "100%" }} data-testid="dictionary-editor">
      <Group justify="space-between" wrap="wrap" gap="xs">
        <Group gap="xs" wrap="nowrap">
          <Text size="sm" fw={700}>{path}</Text>
          <Badge variant="light" size="sm">{rows.length} entries</Badge>
          <Text size="xs" c={status === "Saved" ? "dimmed" : "red"} data-testid="dd-status">{status}</Text>
        </Group>
        <Group gap="xs" wrap="nowrap">
          <TextInput size="xs" placeholder="Filter…" value={filter} onChange={(e) => setFilter(e.currentTarget.value)} aria-label="Filter entries" />
          <Button size="xs" onClick={() => add()} data-testid="dd-add">Add entry</Button>
        </Group>
      </Group>
      {undoBar}
      <div style={{ flex: 1, overflow: "auto" }}>
        <Table striped highlightOnHover stickyHeader withTableBorder fz="xs" data-testid="dd-table">
          <Table.Thead>
            <Table.Tr>
              {["Name", "Class", "Type", "Value", "Min", "Max", "Unit", "Description", "Tunable", "C symbol", "Used by", ""].map((h) => (
                <Table.Th key={h}>{h}</Table.Th>
              ))}
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {visible.map(({ r, i }) => {
              const uses = whereUsed(project, r.id);
              const errs = Object.values(checked[i].errors);
              return (
                <Table.Tr key={r.id} data-testid={`dd-row-${i}`}>
                  <Table.Td>{cell(i, "name", 130)}</Table.Td>
                  <Table.Td>
                    <NativeSelect size="xs" data={CLASSES} value={r.cls} onChange={(e) => set(i, { cls: e.currentTarget.value as EntryClass })} aria-label={`${r.name} class`} data-testid={`dd-class-${i}`} />
                  </Table.Td>
                  <Table.Td>
                    <NativeSelect size="xs" data={[...SCALAR_TYPES]} value={r.type} onChange={(e) => set(i, { type: e.currentTarget.value as ScalarType })} aria-label={`${r.name} type`} data-testid={`dd-type-${i}`} />
                  </Table.Td>
                  <Table.Td>{cell(i, "value", 80, r.type === "bool" ? "true/false" : "0")}</Table.Td>
                  <Table.Td>{r.type === "bool" ? "—" : cell(i, "min", 70)}</Table.Td>
                  <Table.Td>{r.type === "bool" ? "—" : cell(i, "max", 70)}</Table.Td>
                  <Table.Td>{cell(i, "units", 60, "°C")}</Table.Td>
                  <Table.Td>{cell(i, "description", 200)}</Table.Td>
                  <Table.Td>
                    <Checkbox size="xs" checked={r.tunable} onChange={(e) => set(i, { tunable: e.currentTarget.checked })} aria-label={`${r.name} tunable`} />
                  </Table.Td>
                  <Table.Td>{cell(i, "c_symbol", 100, r.name)}</Table.Td>
                  <Table.Td>
                    <Popover position="bottom-end" shadow="md" withinPortal>
                      <Popover.Target>
                        <Button size="compact-xs" variant={uses.length ? "light" : "subtle"} color={uses.length ? "blue" : "gray"} data-testid={`dd-used-${i}`}>
                          {uses.length} block{uses.length === 1 ? "" : "s"}
                        </Button>
                      </Popover.Target>
                      <Popover.Dropdown>
                        <Stack gap={2} data-testid={`dd-used-list-${i}`}>
                          <Text size="xs" c="dimmed">Parameter blocks with param_id = {r.id}</Text>
                          {uses.length === 0 && <Text size="xs">Not used by any block.</Text>}
                          {uses.map((u) => (
                            <Button key={u.model + u.blockId} size="compact-xs" variant="subtle" onClick={() => onReveal(u.model, u.blockId)} data-testid={`dd-reveal-${u.blockId}`}>
                              {u.model.split("/").pop()} › {u.blockName}
                            </Button>
                          ))}
                        </Stack>
                      </Popover.Dropdown>
                    </Popover>
                  </Table.Td>
                  <Table.Td>
                    <Group gap={2} wrap="nowrap">
                      {errs.length > 0 && (
                        <Tooltip label={errs.join("; ")}>
                          <Text size="xs" c="red" data-testid={`dd-error-${i}`}>⚠ {errs[0]}</Text>
                        </Tooltip>
                      )}
                      <ActionIcon size="sm" variant="subtle" onClick={() => add(r)} aria-label={`Duplicate ${r.name}`}>⧉</ActionIcon>
                      <ActionIcon size="sm" variant="subtle" color="red" onClick={() => {
                          const prev = rows;
                          update(rows.filter((_, j) => j !== i));
                          offerUndo({ label: `Deleted entry ${r.name}`, restore: () => update(prev) });
                        }} aria-label={`Delete ${r.name}`} data-testid={`dd-delete-${i}`}>✕</ActionIcon>
                    </Group>
                  </Table.Td>
                </Table.Tr>
              );
            })}
          </Table.Tbody>
        </Table>
        {rows.length === 0 && (
          <Text size="xs" c="dimmed" p="sm">No entries yet. Add one, then reference it from a Parameter block (Block tab → Dictionary entry).</Text>
        )}
      </div>
    </Stack>
  );
}
