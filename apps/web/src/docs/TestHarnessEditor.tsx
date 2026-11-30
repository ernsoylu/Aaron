/**
 * Test harness / Test Manager for one `.test` suite (Simulink Test style).
 *
 * The suite binds to a model under test (`model`). Each case drives every
 * Inport with a stimulus generator (constant, step, ramp, pulse or a manual
 * per-tick table) and checks the output against expected values (the
 * baseline). Cases run on the MIL interpreter in Wasm; "Capture baseline"
 * records the current output as the expected values.
 *
 * File format: the engine's `.test` format (`stimuli`, `expectations`,
 * `initial_calibration`) plus `model` and, per case, `stimulus_spec` so
 * generators stay editable.
 */

import React, { useEffect, useMemo, useState, type ReactElement } from "react";
import { ActionIcon, Badge, Button, Group, NativeSelect, ScrollArea, Stack, Table, Text, TextInput, Tooltip } from "@mantine/core";
import type { ScalarType } from "../schema/types";
import { parseModelFile, type Project } from "../project/project";
import {
  modelInterface, runSuite, simulate,
  type CaseResult, type EngineCase, type EngineModel, type ModelInterface, type Sample, type SignalJson,
} from "../engine/wasm";
import { dictionaryCalibration } from "./DictionaryEditor";
import { parseValue, showValue } from "./values";

// ─── File format ────────────────────────────────────────────────────────────

export type Generator =
  | { kind: "constant"; value: string }
  | { kind: "step"; time: string; before: string; after: string }
  | { kind: "ramp"; start: string; slope: string }
  | { kind: "pulse"; period: string; width: string; low: string; high: string }
  | { kind: "manual" };

export interface SuiteCase extends EngineCase {
  stimulus_spec?: Record<string, Generator>;
}

export interface SuiteDoc {
  id: string;
  description?: string;
  oracle_revision?: string;
  model?: string;
  initial_calibration?: Record<string, SignalJson>;
  cases: SuiteCase[];
  [k: string]: unknown;
}

/** Engine model of a project model file. */
export function engineModel(p: Project, path: string): EngineModel | null {
  try {
    const m = parseModelFile(p.contents[path]).model;
    return { id: m.id, name: m.name, blocks: m.blocks, connections: m.connections };
  } catch {
    return null;
  }
}

// ─── Stimulus generation ────────────────────────────────────────────────────

const GEN_KINDS: Generator["kind"][] = ["constant", "step", "ramp", "pulse", "manual"];

function defaultGen(kind: Generator["kind"], ty: ScalarType): Generator {
  const zero = ty === "bool" ? "false" : "0";
  const one = ty === "bool" ? "true" : "1";
  switch (kind) {
    case "constant": return { kind, value: zero };
    case "step": return { kind, time: "5", before: zero, after: one };
    case "ramp": return { kind, start: "0", slope: "1" };
    case "pulse": return { kind, period: "10", width: "5", low: zero, high: one };
    case "manual": return { kind };
  }
}

/** Value at tick `t` as text, or an error. Manual columns read `manual[t]`. */
function genAt(g: Generator, t: number, ty: ScalarType, manual: string[]): string {
  switch (g.kind) {
    case "constant": return g.value;
    case "step": return t < Number(g.time) ? g.before : g.after;
    case "ramp": {
      const v = Number(g.start) + Number(g.slope) * t;
      return String(ty === "f32" || ty === "f64" ? v : Math.round(v));
    }
    case "pulse": return t % Math.max(1, Number(g.period)) < Number(g.width) ? g.high : g.low;
    case "manual": return manual[t] ?? manual[manual.length - 1] ?? "";
  }
}

/** Dense per-tick values (ZOH) of sparse samples. */
function dense(samples: Sample[] | undefined, n: number): string[] {
  const out: string[] = [];
  const sorted = [...(samples ?? [])].sort((a, b) => a.tick - b.tick);
  let cur = "";
  for (let t = 0, i = 0; t < n; t++) {
    while (i < sorted.length && sorted[i].tick <= t) cur = showValue(sorted[i++].value);
    out.push(cur);
  }
  return out;
}

/** Sparse change-point samples of typed per-tick values. */
function sparse(values: (number | boolean)[]): Sample[] {
  return values.flatMap((v, t) => (t === 0 || v !== values[t - 1] ? [{ tick: t, value: v }] : []));
}

// ─── Component ──────────────────────────────────────────────────────────────

interface Props {
  path: string;
  text: string;
  project: Project;
  /** The project with unsaved diagram edits flushed (used before runs). */
  latest(): Project;
  onSave(text: string): void;
  results: Record<string, CaseResult>;
  onResults(results: Record<string, CaseResult>): void;
  /** Case to select (from the Test Manager panel or a requirement link). */
  focusCase: string | null;
  /** Requirement IDs linked to each case (read-only). */
  linkedReqs: Record<string, string[]>;
}

const MAX_TICKS = 10_000;

export function TestHarnessEditor(p: Props): ReactElement {
  const [doc, setDoc] = useState<SuiteDoc>(() => JSON.parse(p.text) as SuiteDoc);
  const [sel, setSel] = useState(0);
  const [iface, setIface] = useState<ModelInterface | null>(null);
  const [ifaceError, setIfaceError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  // Manual columns and expected values are edited as text per tick.
  const [manual, setManual] = useState<Record<string, Record<string, string[]>>>({});
  const [expectedText, setExpectedText] = useState<Record<string, string[]>>({});

  const models = p.project.proj.files.filter((f) => f.kind === "model").map((f) => f.path);
  const modelPath = doc.model && models.includes(doc.model) ? doc.model : null;
  const modelText = modelPath ? p.project.contents[modelPath] : undefined;

  // Re-read the model interface whenever the model under test changes.
  useEffect(() => {
    if (!modelPath) { setIface(null); setIfaceError(null); return; }
    const m = engineModel(p.latest(), modelPath); // include unsaved diagram edits
    if (!m) { setIfaceError("model file is not readable"); return; }
    let live = true;
    void modelInterface(m).then((r) => {
      if (!live) return;
      if (r.ok) { setIface(r); setIfaceError(null); } else { setIface(null); setIfaceError(r.error); }
    });
    return () => { live = false; };
  }, [modelPath, modelText]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!p.focusCase) return;
    const i = doc.cases.findIndex((c) => c.id === p.focusCase);
    if (i >= 0) setSel(i);
  }, [p.focusCase]); // eslint-disable-line react-hooks/exhaustive-deps

  const save = (next: SuiteDoc) => {
    setDoc(next);
    p.onSave(JSON.stringify(next, null, 2) + "\n");
  };
  const c = doc.cases[sel] as SuiteCase | undefined;
  const n = c ? Math.min(MAX_TICKS, Math.max(0, Number(c.tick_count) || 0)) : 0;

  /** Generator of input `port` in case `cs` (manual when only samples exist). */
  const genOf = (cs: SuiteCase, port: string, ty: ScalarType): Generator =>
    cs.stimulus_spec?.[port] ?? (cs.stimuli[port]?.length ? { kind: "manual" } : defaultGen("constant", ty));
  const manualOf = (cs: SuiteCase, port: string, ticks: number) =>
    manual[cs.id]?.[port] ?? dense(cs.stimuli[port], ticks);
  const expectedOf = (cs: SuiteCase, ticks: number) =>
    expectedText[cs.id] ?? (iface ? dense(cs.expectations?.[iface.output.signal_id], ticks) : []);

  /**
   * Rebuild the engine fields (`stimuli`, `expectations`) of case `cs` from
   * its generators and text tables; returns the case or the first error.
   */
  function compile(cs: SuiteCase, man = manual, exp = expectedText): { case: SuiteCase } | { error: string } {
    if (!iface) return { error: "the model under test is not valid" };
    const ticks = Math.min(MAX_TICKS, Math.max(0, Number(cs.tick_count) || 0));
    if (!Number.isInteger(Number(cs.tick_count)) || ticks < 1) return { error: "tick count must be a whole number ≥ 1" };
    const stimuli: Record<string, Sample[]> = {};
    const spec: Record<string, Generator> = {};
    for (const inp of iface.inputs) {
      const g = genOf(cs, inp.port_id, inp.type);
      spec[inp.port_id] = g;
      const col = man[cs.id]?.[inp.port_id] ?? dense(cs.stimuli[inp.port_id], ticks);
      const vals: (number | boolean)[] = [];
      for (let t = 0; t < ticks; t++) {
        const r = parseValue(genAt(g, t, inp.type, col), inp.type);
        if (!r.ok) return { error: `${inp.name} at tick ${t}: ${r.error}` };
        vals.push(r.value);
      }
      stimuli[inp.port_id] = sparse(vals);
    }
    const expText = exp[cs.id] ?? dense(cs.expectations?.[iface.output.signal_id], ticks);
    const expSamples: Sample[] = [];
    for (let t = 0; t < ticks; t++) {
      const s = expText[t] ?? "";
      if (s.trim() === "") continue; // blank = not assessed at this tick
      const r = parseValue(s, iface.output.type);
      if (!r.ok) return { error: `expected at tick ${t}: ${r.error}` };
      expSamples.push({ tick: t, value: r.value });
    }
    return {
      case: { ...cs, tick_count: ticks, stimuli, stimulus_spec: spec, expectations: expSamples.length ? { [iface.output.signal_id]: expSamples } : {} },
    };
  }

  /** Apply `patch` to the selected case and save if it compiles. */
  function edit(patch: Partial<SuiteCase>, man = manual, exp = expectedText) {
    if (!c) return;
    const draft = { ...c, ...patch };
    const r = compile(draft, man, exp);
    const cases = doc.cases.map((x, i) => (i === sel ? ("case" in r ? r.case : draft) : x));
    if ("case" in r) { save({ ...doc, cases }); setMessage(null); }
    else { setDoc({ ...doc, cases }); setMessage({ ok: false, text: `Not saved: ${r.error}` }); }
  }
  const setGen = (port: string, g: Generator) => edit({ stimulus_spec: { ...c!.stimulus_spec, [port]: g } });

  const calibration = () => dictionaryCalibration(p.latest());

  async function runAll() {
    if (!modelPath) return;
    const m = engineModel(p.latest(), modelPath);
    if (!m) return;
    setBusy(true);
    const r = await runSuite(m, doc, calibration());
    setBusy(false);
    if (!r.ok) { setMessage({ ok: false, text: r.error }); return; }
    p.onResults(Object.fromEntries(r.cases.map((x) => [x.case_id, x])));
    const failed = r.cases.filter((x) => x.verdict === "fail" || x.verdict === "error").length;
    setMessage({ ok: failed === 0, text: `Ran ${r.cases.length} case(s): ${r.cases.filter((x) => x.verdict === "pass").length} passed, ${failed} failed` });
  }

  async function captureBaseline() {
    if (!c || !modelPath || !iface) return;
    const m = engineModel(p.latest(), modelPath);
    const compiled = compile(c);
    if (!m || !("case" in compiled)) return;
    const r = await simulate(m, compiled.case, { ...calibration(), ...(doc.initial_calibration ?? {}) });
    if (!r.ok) { setMessage({ ok: false, text: r.error }); return; }
    const exp = { ...expectedText, [c.id]: r.outputs.map(showValue) };
    setExpectedText(exp);
    edit({}, manual, exp);
    setMessage({ ok: true, text: `Captured ${r.outputs.length} expected values from the model` });
  }

  function addCase(copy?: SuiteCase) {
    const ids = new Set(doc.cases.map((x) => x.id));
    let k = doc.cases.length + 1;
    while (ids.has(`case_${k}`)) k++;
    const base: SuiteCase = copy
      ? { ...JSON.parse(JSON.stringify(copy)), id: `case_${k}` }
      : { id: `case_${k}`, description: "", tick_count: 20, stimuli: {}, expectations: {} };
    const r = iface ? compile(base, {}, {}) : null;
    save({ ...doc, cases: [...doc.cases, r && "case" in r ? r.case : base] });
    setSel(doc.cases.length);
  }

  const result = c ? p.results[c.id] : undefined;
  const failTicks = useMemo(() => new Set(result?.mismatches.map((m) => m.tick) ?? []), [result]);
  const exp = c ? expectedOf(c, n) : [];
  const verdictColor = (v?: string) => (v === "pass" ? "green" : v === "fail" || v === "error" ? "red" : "gray");

  return (
    <Stack p="xs" gap="xs" style={{ height: "100%" }} data-testid="test-harness-editor">
      {/* Header: suite and model under test */}
      <Group justify="space-between" wrap="wrap" gap="xs">
        <Group gap="xs" wrap="nowrap">
          <Text size="sm" fw={700}>{p.path}</Text>
          <NativeSelect
            size="xs"
            value={modelPath ?? ""}
            onChange={(e) => save({ ...doc, model: e.currentTarget.value || undefined })}
            data={[{ value: "", label: "(choose model under test)" }, ...models.map((m) => ({ value: m, label: m.split("/").pop()! }))]}
            aria-label="Model under test"
            data-testid="th-model"
          />
          {ifaceError && <Text size="xs" c="red" data-testid="th-model-error" lineClamp={1} title={ifaceError}>Model invalid: {ifaceError}</Text>}
        </Group>
        <Group gap="xs" wrap="nowrap">
          <Button size="xs" variant="light" onClick={captureBaseline} disabled={!c || !iface} data-testid="th-capture">Capture baseline</Button>
          <Button size="xs" color="green" onClick={runAll} loading={busy} disabled={!iface || doc.cases.length === 0} data-testid="th-run-all">Run all</Button>
        </Group>
      </Group>
      {message && <Text size="xs" c={message.ok ? "green" : "red"} data-testid="th-message">{message.text}</Text>}
      {iface && (
        <Text size="xs" c="dimmed" data-testid="th-interface">
          Inputs: {iface.inputs.map((i) => `${i.name}: ${i.type}`).join(", ") || "none"} · Output: {iface.output.name}: {iface.output.type}
          {iface.params.length > 0 && ` · Parameters (from dictionary): ${iface.params.map((x) => x.name).join(", ")}`}
        </Text>
      )}

      <Group align="stretch" wrap="nowrap" style={{ flex: 1, minHeight: 0 }} gap="xs">
        {/* Case list */}
        <Stack gap={4} style={{ width: 190, flexShrink: 0 }} data-testid="th-cases">
          <Group justify="space-between">
            <Text size="xs" fw={700}>Test cases</Text>
            <Button size="compact-xs" onClick={() => addCase()} data-testid="th-add-case">+ Case</Button>
          </Group>
          <ScrollArea style={{ flex: 1 }}>
            {doc.cases.map((x, i) => (
              <Group key={i} gap={2} wrap="nowrap">
                <Button
                  size="compact-xs"
                  variant={i === sel ? "light" : "subtle"}
                  color="dark"
                  justify="flex-start"
                  style={{ flex: 1 }}
                  onClick={() => setSel(i)}
                  data-testid={`th-case-${i}`}
                >
                  {x.id}
                </Button>
                <Badge size="xs" color={verdictColor(p.results[x.id]?.verdict)} data-testid={`th-verdict-${i}`}>
                  {p.results[x.id]?.verdict ?? "not run"}
                </Badge>
              </Group>
            ))}
            {doc.cases.length === 0 && <Text size="xs" c="dimmed">No cases. Choose the model under test, then add a case.</Text>}
          </ScrollArea>
        </Stack>

        {/* Selected case */}
        {c && (
          <Stack gap="xs" style={{ flex: 1, minWidth: 0 }} data-testid="th-case-detail">
            <Group gap="xs" wrap="nowrap" align="flex-end">
              <TextInput
                size="xs"
                label="Case ID"
                value={c.id}
                onChange={(e) => {
                  const id = e.currentTarget.value;
                  if (!id || doc.cases.some((x, i) => i !== sel && x.id === id)) return;
                  edit({ id });
                }}
                data-testid="th-case-id"
                style={{ width: 140 }}
              />
              <TextInput size="xs" label="Description" value={c.description ?? ""} onChange={(e) => edit({ description: e.currentTarget.value })} style={{ flex: 1 }} data-testid="th-case-desc" />
              <TextInput
                size="xs"
                label="Ticks"
                value={String(c.tick_count)}
                onChange={(e) => edit({ tick_count: e.currentTarget.value as unknown as number })}
                data-testid="th-ticks"
                style={{ width: 70 }}
              />
              <ActionIcon variant="subtle" onClick={() => addCase(c)} aria-label="Duplicate case" data-testid="th-dup-case">⧉</ActionIcon>
              <ActionIcon
                variant="subtle"
                color="red"
                aria-label="Delete case"
                data-testid="th-delete-case"
                onClick={() => { save({ ...doc, cases: doc.cases.filter((_, i) => i !== sel) }); setSel(Math.max(0, sel - 1)); }}
              >
                ✕
              </ActionIcon>
            </Group>
            <Group gap="xs">
              <Text size="xs" c="dimmed">Verifies:</Text>
              {(p.linkedReqs[c.id] ?? []).map((r) => <Badge key={r} size="xs" variant="outline">{r}</Badge>)}
              {!(p.linkedReqs[c.id] ?? []).length && <Text size="xs" c="dimmed">no requirement linked</Text>}
              {result && (
                <Badge color={verdictColor(result.verdict)} data-testid="th-result">
                  {result.verdict}
                  {result.first_failing_tick !== undefined ? ` — first failing tick ${result.first_failing_tick}` : ""}
                </Badge>
              )}
              {result?.error && <Text size="xs" c="red">{result.error}</Text>}
            </Group>

            {iface && (
              <>
                {/* Stimulus generators, one per input */}
                <Group gap="xs" wrap="wrap" data-testid="th-generators">
                  {iface.inputs.map((inp, k) => {
                    const g = genOf(c, inp.port_id, inp.type);
                    const field = (key: string, label: string, w = 56) => (
                      <TextInput
                        key={key}
                        size="xs"
                        label={label}
                        value={(g as Record<string, string>)[key]}
                        onChange={(e) => setGen(inp.port_id, { ...g, [key]: e.currentTarget.value } as Generator)}
                        data-testid={`th-gen-${k}-${key}`}
                        style={{ width: w }}
                      />
                    );
                    return (
                      <Group key={inp.port_id} gap={4} align="flex-end" wrap="nowrap" style={{ border: "1px solid #dee2e6", borderRadius: 4, padding: "2px 6px" }}>
                        <Text size="xs" fw={700} style={{ alignSelf: "center" }}>{inp.name}</Text>
                        <NativeSelect
                          size="xs"
                          label="Signal"
                          value={g.kind}
                          data={GEN_KINDS.filter((x) => !(inp.type === "bool" && x === "ramp"))}
                          onChange={(e) => {
                            const kind = e.currentTarget.value as Generator["kind"];
                            const man = kind === "manual"
                              ? { ...manual, [c.id]: { ...manual[c.id], [inp.port_id]: Array.from({ length: n }, (_, t) => genAt(g, t, inp.type, manualOf(c, inp.port_id, n))) } }
                              : manual;
                            setManual(man);
                            edit({ stimulus_spec: { ...c.stimulus_spec, [inp.port_id]: defaultGen(kind, inp.type) } }, man);
                          }}
                          data-testid={`th-gen-${k}-kind`}
                        />
                        {g.kind === "constant" && field("value", "Value")}
                        {g.kind === "step" && [field("time", "At tick"), field("before", "Before"), field("after", "After")]}
                        {g.kind === "ramp" && [field("start", "Start"), field("slope", "Slope/tick")]}
                        {g.kind === "pulse" && [field("period", "Period"), field("width", "Width"), field("low", "Low"), field("high", "High")]}
                        {g.kind === "manual" && <Text size="xs" c="dimmed">edit in table</Text>}
                      </Group>
                    );
                  })}
                </Group>

                {/* Per-tick table: inputs, expected, actual */}
                <div style={{ flex: 1, minHeight: 0, overflow: "auto" }}>
                  <Table stickyHeader withTableBorder fz="xs" data-testid="th-table" verticalSpacing={1}>
                    <Table.Thead>
                      <Table.Tr>
                        <Table.Th>Tick</Table.Th>
                        {iface.inputs.map((i) => <Table.Th key={i.port_id}>{i.name}</Table.Th>)}
                        <Table.Th>Expected {iface.output.name}</Table.Th>
                        <Table.Th>Actual</Table.Th>
                        <Table.Th />
                      </Table.Tr>
                    </Table.Thead>
                    <Table.Tbody>
                      {Array.from({ length: n }, (_, t) => {
                        const bad = failTicks.has(t);
                        return (
                          <Table.Tr key={t} style={bad ? { background: "#fff5f5" } : undefined} data-testid={`th-row-${t}`}>
                            <Table.Td>{t}</Table.Td>
                            {iface.inputs.map((inp, k) => {
                              const g = genOf(c, inp.port_id, inp.type);
                              const col = manualOf(c, inp.port_id, n);
                              return (
                                <Table.Td key={inp.port_id}>
                                  {g.kind === "manual" ? (
                                    <input
                                      value={col[t] ?? ""}
                                      onChange={(e) => {
                                        const next = [...col];
                                        next[t] = e.currentTarget.value;
                                        const man = { ...manual, [c.id]: { ...manual[c.id], [inp.port_id]: next } };
                                        setManual(man);
                                        edit({}, man);
                                      }}
                                      aria-label={`${inp.name} at tick ${t}`}
                                      data-testid={`th-in-${k}-${t}`}
                                      style={CELL}
                                    />
                                  ) : (
                                    <span data-testid={`th-in-${k}-${t}`}>{genAt(g, t, inp.type, col)}</span>
                                  )}
                                </Table.Td>
                              );
                            })}
                            <Table.Td>
                              <input
                                value={exp[t] ?? ""}
                                placeholder="—"
                                onChange={(e) => {
                                  const next = Array.from({ length: n }, (_, i) => exp[i] ?? "");
                                  next[t] = e.currentTarget.value;
                                  const all = { ...expectedText, [c.id]: next };
                                  setExpectedText(all);
                                  edit({}, manual, all);
                                }}
                                aria-label={`Expected at tick ${t}`}
                                data-testid={`th-exp-${t}`}
                                style={{ ...CELL, borderColor: bad ? "#fa5252" : "#dee2e6" }}
                              />
                            </Table.Td>
                            <Table.Td data-testid={`th-act-${t}`}>{result ? showValue(result.actual[t]) : ""}</Table.Td>
                            <Table.Td>
                              {result && exp[t]?.trim() ? (
                                <Tooltip label={bad ? "expected ≠ actual" : "matches"}>
                                  <span style={{ color: bad ? "#e03131" : "#2f9e44" }}>{bad ? "✗" : "✓"}</span>
                                </Tooltip>
                              ) : null}
                            </Table.Td>
                          </Table.Tr>
                        );
                      })}
                    </Table.Tbody>
                  </Table>
                </div>
              </>
            )}
          </Stack>
        )}
      </Group>
    </Stack>
  );
}

const CELL: React.CSSProperties = { width: 80, fontSize: 11, padding: "1px 4px", border: "1px solid #dee2e6", borderRadius: 3 };
