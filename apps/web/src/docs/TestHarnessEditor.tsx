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
import { ActionIcon, Badge, Button, Group, NativeSelect, ScrollArea, Stack, Table, Tabs, Text, TextInput, Tooltip } from "@mantine/core";
import type { ScalarType } from "../schema/types";
import { parseModelFile, type Project } from "../project/project";
import {
  modelInterface, runSuite, simulate,
  type CaseResult, type EngineCase, type EngineModel, type ModelInterface, type Sample, type SignalJson,
} from "../engine/wasm";
import { dictionaryCalibration } from "./DictionaryEditor";
import { useUndo } from "./useUndo";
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
  /** Results of every suite this session (Results tab). */
  allResults: Record<string, Record<string, CaseResult>>;
  onOpenCase(test: string, caseId: string): void;
}

/** Per-tick traces of one simulated case (inputs as stimulated, output as computed). */
interface Trace {
  inputs: { name: string; values: SignalJson[] }[];
  output: { name: string; values: SignalJson[] };
  expected: SignalJson[] | null;
}

const MAX_TICKS = 10_000;

export function TestHarnessEditor(p: Props): ReactElement {
  const [doc, setDoc] = useState<SuiteDoc>(() => JSON.parse(p.text) as SuiteDoc);
  const [sel, setSel] = useState(0);
  const [iface, setIface] = useState<ModelInterface | null>(null);
  const [ifaceError, setIfaceError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const [undoBar, offerUndo] = useUndo();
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
    setSimTab("results");
    setSimOpen(true);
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
  // Long cases render only the rows in view (plus a buffer); spacer rows keep the scroll height.
  const [view, setView] = useState({ top: 0, height: 600 });
  const windowed = n > WINDOW_MIN;
  const first = windowed ? Math.max(0, Math.floor(view.top / ROW_H) - ROW_BUFFER) : 0;
  const last = windowed ? Math.min(n, Math.ceil((view.top + view.height) / ROW_H) + ROW_BUFFER) : n;
  // ── Simulation: step/run the selected case on the model, tick by tick ──────
  const [trace, setTrace] = useState<Trace | null>(null);
  const [simTick, setSimTick] = useState(0);
  const [running, setRunning] = useState(false);
  const [simError, setSimError] = useState<string | null>(null);
  const [simTab, setSimTab] = useState<string | null>("scope");
  const [simOpen, setSimOpen] = useState(true);
  // Any edit to the case or the model makes the trace stale.
  const traceKey = `${sel}:${JSON.stringify(c ?? null)}:${modelText ?? ""}`;
  useEffect(() => { setTrace(null); setSimTick(0); setRunning(false); setSimError(null); }, [traceKey]);

  /** Simulate the selected case once; later steps only reveal more ticks. */
  async function ensureTrace(): Promise<Trace | null> {
    if (trace) return trace;
    if (!c || !modelPath || !iface) return null;
    const m = engineModel(p.latest(), modelPath);
    const compiled = compile(c);
    if (!m || !("case" in compiled)) { setSimError("error" in compiled ? compiled.error : "model is not readable"); return null; }
    const r = await simulate(m, compiled.case, { ...calibration(), ...(doc.initial_calibration ?? {}) });
    if (!r.ok) { setSimError(r.error); return null; }
    const ticks = compiled.case.tick_count;
    const t: Trace = {
      inputs: iface.inputs.map((i) => ({ name: i.name, values: dense(compiled.case.stimuli[i.port_id], ticks).map(toSignal) })),
      output: { name: iface.output.name, values: r.outputs },
      expected: compiled.case.expectations?.[iface.output.signal_id] ? dense(compiled.case.expectations[iface.output.signal_id], ticks).map((x) => (x === "" ? "" : toSignal(x))) : null,
    };
    setTrace(t);
    setSimError(null);
    return t;
  }
  async function simStep() {
    setRunning(false);
    if (await ensureTrace()) setSimTick((k) => Math.min(k + 1, n));
  }
  async function simRun() {
    if (!(await ensureTrace())) return;
    if (simTick >= n) setSimTick(0);
    setRunning(true);
  }
  useEffect(() => {
    if (!running) return;
    const id = window.setInterval(() => setSimTick((k) => Math.min(k + 1, n)), SIM_TICK_MS);
    return () => window.clearInterval(id);
  }, [running, n]);
  useEffect(() => { if (running && simTick >= n) setRunning(false); }, [running, simTick, n]);
  const simReset = () => { setRunning(false); setSimTick(0); };
  const canSim = !!(c && iface);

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
      {undoBar}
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
                aria-label={`Delete case ${c.id}`}
                data-testid="th-delete-case"
                onClick={() => {
                  const prev = doc, at = sel;
                  save({ ...doc, cases: doc.cases.filter((_, i) => i !== sel) });
                  setSel(Math.max(0, sel - 1));
                  offerUndo({ label: `Deleted case ${c.id}`, restore: () => { save(prev); setSel(at); } });
                }}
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
                      <Group key={inp.port_id} gap={4} align="flex-end" wrap="nowrap" style={{ border: "1px solid var(--mantine-color-gray-3)", borderRadius: 4, padding: "2px 6px" }}>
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
                <div
                  style={{ flex: 1, minHeight: 0, overflow: "auto" }}
                  onScroll={windowed ? (e) => setView({ top: e.currentTarget.scrollTop, height: e.currentTarget.clientHeight }) : undefined}
                >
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
                      {first > 0 && <tr aria-hidden="true" style={{ height: first * ROW_H }} />}
                      {Array.from({ length: last - first }, (_, k) => {
                        const t = first + k;
                        const bad = failTicks.has(t);
                        return (
                          <Table.Tr
                            key={t}
                            style={{ height: ROW_H, ...(bad ? { background: "var(--mantine-color-red-light)" } : t === simTick - 1 ? { background: "var(--mantine-color-blue-light)" } : {}) }}
                            data-testid={`th-row-${t}`}
                            data-current={t === simTick - 1 || undefined}
                          >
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
                                style={{ ...CELL, borderColor: bad ? "var(--mantine-color-red-filled)" : "var(--mantine-color-gray-4)" }}
                              />
                            </Table.Td>
                            <Table.Td data-testid={`th-act-${t}`}>{result ? showValue(result.actual[t]) : trace && t < simTick ? showValue(trace.output.values[t]) : ""}</Table.Td>
                            <Table.Td>
                              {result && exp[t]?.trim() ? (
                                <Tooltip label={bad ? "expected ≠ actual" : "matches"}>
                                  <span style={{ color: bad ? "var(--mantine-color-red-text)" : "var(--mantine-color-green-text)" }}>{bad ? "✗" : "✓"}</span>
                                </Tooltip>
                              ) : null}
                            </Table.Td>
                          </Table.Tr>
                        );
                      })}
                      {last < n && <tr aria-hidden="true" style={{ height: (n - last) * ROW_H }} />}
                    </Table.Tbody>
                  </Table>
                </div>
              </>
            )}
          </Stack>
        )}
      </Group>

      {/* ── Simulation: controls, scope and results ─────────────────── */}
      <div
        style={{ borderTop: "1px solid var(--mantine-color-gray-3)", height: simOpen ? "clamp(160px, 36%, 240px)" : 34, flexShrink: 0, display: "flex", flexDirection: "column" }}
        data-testid="sim-panel"
        role="region"
        aria-label="Simulation — controls, scope and test results"
      >
        <Group
          gap={8}
          px={4}
          py={4}
          wrap="nowrap"
          data-testid="sim-controls"
          role="toolbar"
          aria-label="Simulation controls"
          data-tick={simTick}
          data-running={running}
          data-paused={!running && simTick > 0 && simTick < n}
        >
          <Text size="xs" fw={700} id="sim-panel-first-focusable" tabIndex={-1}>Simulation</Text>
          <Tooltip label="Advance the selected case one tick">
            <Button size="xs" variant="light" data-testid="sim-step-btn" aria-label="Step simulation one tick" onClick={() => void simStep()} disabled={!canSim || simTick >= n}>Step</Button>
          </Tooltip>
          <Tooltip label="Run the selected case to the end">
            <Button size="xs" variant="light" color="green" data-testid="sim-run-btn" aria-label="Run simulation" onClick={() => void simRun()} disabled={!canSim || running}>Run</Button>
          </Tooltip>
          <Button size="xs" variant="light" color="orange" data-testid="sim-pause-btn" aria-label="Pause simulation" onClick={() => setRunning(false)} disabled={!running}>Pause</Button>
          <Button size="xs" variant="light" color="red" data-testid="sim-reset-btn" aria-label="Reset simulation to tick 0" onClick={simReset} disabled={!canSim}>Reset</Button>
          <Text size="xs" c="dimmed" data-testid="sim-tick-label" aria-label={`Simulation tick: ${simTick}`}>
            Tick: {simTick} / {n}{running ? " ▶" : ""}
          </Text>
          {!canSim && <Text size="xs" c="dimmed">Choose the model under test and a case to simulate.</Text>}
          {simError && <Text size="xs" c="red" data-testid="sim-error" lineClamp={1} title={simError}>{simError}</Text>}
          <ActionIcon size="sm" variant="subtle" color="gray" ml="auto" onClick={() => setSimOpen((o) => !o)} aria-label={simOpen ? "Collapse simulation panel" : "Expand simulation panel"} data-testid="sim-collapse">
            {simOpen ? "﹀" : "︿"}
          </ActionIcon>
        </Group>
        {simOpen && (
          <Tabs value={simTab} onChange={setSimTab} style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
            <Tabs.List>
              <Tabs.Tab value="scope" data-testid="sim-tab-scope">Scope</Tabs.Tab>
              <Tabs.Tab value="results" data-testid="sim-tab-results">Results</Tabs.Tab>
            </Tabs.List>
            <Tabs.Panel value="scope" style={{ flex: 1, minHeight: 0, overflow: "auto", padding: 6 }}>
              <Scope trace={trace} tick={simTick} ticks={n} />
            </Tabs.Panel>
            <Tabs.Panel value="results" style={{ flex: 1, minHeight: 0, overflow: "auto", padding: 6 }}>
              <TestManagerResults results={p.allResults} onOpen={p.onOpenCase} />
            </Tabs.Panel>
          </Tabs>
        )}
      </div>
    </Stack>
  );
}

const SIM_TICK_MS = 120;

/** Tick-table rows are a fixed height so long cases can be windowed. */
const ROW_H = 26;
const ROW_BUFFER = 20;
/** Cases up to this many ticks render every row (no windowing). */
const WINDOW_MIN = 200;

const toSignal = (x: string): SignalJson => (x === "true" ? true : x === "false" ? false : Number(x));
const num = (v: SignalJson | undefined) => (typeof v === "boolean" ? Number(v) : typeof v === "number" ? v : NaN);

const LANE_H = 44;
const SCOPE_COLORS = ["#1c7ed6", "#2f9e44", "#e8590c", "#ae3ec9", "#0c8599"];

/**
 * Scope: one lane per signal (inputs, then output with the expected values
 * dashed), drawn as zero-order-hold steps up to the current tick.
 */
function Scope({ trace, tick, ticks }: { trace: Trace | null; tick: number; ticks: number }): ReactElement {
  if (!trace || tick === 0)
    return (
      <div data-testid="scope-panel" role="region" aria-label="Scope waveform display">
        <Text size="xs" c="dimmed" data-testid="scope-no-probes">
          Press Step or Run to simulate the selected case; inputs and output are plotted here tick by tick.
        </Text>
      </div>
    );
  const lanes = [
    ...trace.inputs.map((x, i) => ({ ...x, color: SCOPE_COLORS[i % SCOPE_COLORS.length], expected: null as SignalJson[] | null })),
    { ...trace.output, color: "#c92a2a", expected: trace.expected },
  ];
  const W = 1000;
  const x = (t: number) => (t / Math.max(1, ticks)) * W;
  const path = (vals: SignalJson[], lo: number, hi: number, y0: number) => {
    const y = (v: number) => y0 + LANE_H - 6 - ((v - lo) / (hi - lo || 1)) * (LANE_H - 12);
    let d = "";
    for (let t = 0; t < Math.min(tick, vals.length); t++) {
      const v = num(vals[t]);
      if (Number.isNaN(v)) continue;
      d += `${d ? "L" : "M"}${x(t)},${y(v)} L${x(t + 1)},${y(v)} `;
    }
    return d;
  };
  return (
    <div data-testid="scope-panel" role="region" aria-label="Scope waveform display" style={{ display: "flex", gap: 6 }}>
      <div style={{ width: 110, flexShrink: 0 }}>
        {lanes.map((l) => (
          <div key={l.name} style={{ height: LANE_H, fontSize: 11, display: "flex", flexDirection: "column", justifyContent: "center" }} data-testid={`scope-lane-${l.name}`}>
            <span style={{ color: l.color, fontWeight: 700 }}>{l.name}</span>
            <span style={{ color: "var(--mantine-color-dimmed)" }} data-testid={`scope-value-${l.name}`}>{showValue(l.values[tick - 1])}</span>
          </div>
        ))}
      </div>
      <svg viewBox={`0 0 ${W} ${lanes.length * LANE_H}`} preserveAspectRatio="none" style={{ flex: 1, height: lanes.length * LANE_H }} aria-hidden="true">
        {lanes.map((l, i) => {
          const all = [...l.values, ...(l.expected ?? [])].map(num).filter((v) => !Number.isNaN(v));
          const lo = Math.min(...all), hi = Math.max(...all);
          const y0 = i * LANE_H;
          return (
            <g key={l.name}>
              <rect x={0} y={y0 + 2} width={W} height={LANE_H - 4} style={{ fill: "var(--mantine-color-gray-0)" }} />
              {l.expected && <path d={path(l.expected, lo, hi, y0)} style={{ stroke: "var(--mantine-color-gray-6)" }} strokeDasharray="6 4" fill="none" vectorEffect="non-scaling-stroke" />}
              <path d={path(l.values, lo, hi, y0)} stroke={l.color} strokeWidth={2} fill="none" vectorEffect="non-scaling-stroke" />
            </g>
          );
        })}
        <line x1={x(tick)} x2={x(tick)} y1={0} y2={lanes.length * LANE_H} style={{ stroke: "var(--mantine-color-gray-5)" }} vectorEffect="non-scaling-stroke" />
      </svg>
    </div>
  );
}

/** Test Manager results: last MIL verdict of every case run this session. */
function TestManagerResults({ results, onOpen }: {
  results: Record<string, Record<string, CaseResult>>;
  onOpen(path: string, caseId: string): void;
}): ReactElement {
  const rows = Object.entries(results).flatMap(([path, cases]) => Object.values(cases).map((c) => ({ path, c })));
  if (rows.length === 0)
    return (
      <Text size="xs" c="dimmed" data-testid="test-manager-empty">
        No results yet. Press Run all to run every case on the model (MIL, in the browser). SIL runs the compiled C from the CLI:
        <code> aaron test &lt;cli-project.json&gt; --backend native</code>
      </Text>
    );
  const pass = rows.filter((r) => r.c.verdict === "pass").length;
  return (
    <Stack gap={4} data-testid="test-manager-results">
      <Group gap="xs">
        <Badge color={pass === rows.length ? "green" : "red"}>{pass}/{rows.length} passed</Badge>
      </Group>
      <Table fz="xs" withTableBorder verticalSpacing={2} highlightOnHover>
        <Table.Thead>
          <Table.Tr><Table.Th>Suite</Table.Th><Table.Th>Case</Table.Th><Table.Th>Verdict</Table.Th><Table.Th>First failing tick</Table.Th><Table.Th>Assessed</Table.Th></Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.map(({ path, c }) => (
            <Table.Tr
              key={path + c.case_id}
              style={{ cursor: "pointer" }}
              onClick={() => onOpen(path, c.case_id)}
              onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onOpen(path, c.case_id); } }}
              tabIndex={0}
              aria-label={`Open ${c.case_id} in ${path.split("/").pop()}`}
              data-testid={`tm-row-${c.case_id}`}
            >
              <Table.Td>{path.split("/").pop()}</Table.Td>
              <Table.Td>{c.case_id}</Table.Td>
              <Table.Td><Badge size="xs" color={c.verdict === "pass" ? "green" : c.verdict === "unassessed" ? "gray" : "red"}>{c.verdict}</Badge></Table.Td>
              <Table.Td>{c.first_failing_tick ?? "—"}</Table.Td>
              <Table.Td>{c.assessed}</Table.Td>
            </Table.Tr>
          ))}
        </Table.Tbody>
      </Table>
    </Stack>
  );
}


const CELL: React.CSSProperties = { width: 80, fontSize: 12, padding: "1px 4px", border: "1px solid var(--mantine-color-gray-4)", borderRadius: 3, fontFamily: "inherit" };
