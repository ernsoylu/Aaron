/**
 * Requirements window (`.req`), modelled on the Requirements Toolbox editor:
 * a requirement table with a detail pane, "implements" links to model
 * blocks, "verifies" links to test cases, implementation / verification
 * status, and a traceability matrix that can highlight missing links.
 */

import React, { useState, type ReactElement } from "react";
import { ActionIcon, Badge, Button, Checkbox, Group, NativeSelect, SegmentedControl, Stack, Table, Text, TextInput, Textarea, Tooltip, UnstyledButton } from "@mantine/core";
import type { Project } from "../project/project";
import { linkValid, modelBlocks, testCases, type Link, type Requirement } from "../project/links";
import type { CaseResult } from "../engine/wasm";
import { useUndo } from "./useUndo";

export interface BlockPick {
  model: string;
  block: string;
  name: string;
}

interface Props {
  path: string;
  text: string;
  project: Project;
  onSave(text: string): void;
  /** Last block selected in any model (for "Link to selected block"). */
  pick: BlockPick | null;
  results: Record<string, Record<string, CaseResult>>;
  onRevealBlock(model: string, block: string): void;
  onOpenCase(test: string, caseId: string): void;
}

type Impl = "implemented" | "missing";
type Verif = "verified" | "failed" | "not run" | "no tests";

export function reqStatus(p: Project, r: Requirement, results: Props["results"]): { impl: Impl; verif: Verif; broken: number } {
  const links = r.links ?? [];
  const valid = links.filter((l) => linkValid(p, l));
  const impl: Impl = valid.some((l) => l.type === "implements") ? "implemented" : "missing";
  const vs = valid.filter((l): l is Extract<Link, { type: "verifies" }> => l.type === "verifies");
  const verdicts = vs.map((l) => results[l.test]?.[l.case]?.verdict);
  const verif: Verif = vs.length === 0 ? "no tests"
    : verdicts.some((v) => v === "fail" || v === "error") ? "failed"
    : verdicts.every((v) => v === "pass") ? "verified" : "not run";
  return { impl, verif, broken: links.length - valid.length };
}

const COLOR: Record<string, string> = { implemented: "green", missing: "orange", verified: "green", failed: "red", "not run": "gray", "no tests": "orange" };
const sameLink = (a: Link, b: Link) =>
  a.type === b.type && (a.type === "implements" ? a.model === (b as typeof a).model && a.block === (b as typeof a).block
    : a.test === (b as typeof a).test && a.case === (b as typeof a).case);

export function RequirementsEditor(p: Props): ReactElement {
  const [doc, setDoc] = useState(() => JSON.parse(p.text) as { requirements: Requirement[] } & Record<string, unknown>);
  const [sel, setSel] = useState(0);
  const [view, setView] = useState<"table" | "matrix">("table");
  const [highlight, setHighlight] = useState(false);
  const [caseChoice, setCaseChoice] = useState("");
  const [undoBar, offerUndo] = useUndo();

  const reqs = doc.requirements;
  const save = (requirements: Requirement[]) => {
    const next = { ...doc, requirements };
    setDoc(next);
    p.onSave(JSON.stringify(next, null, 2) + "\n");
  };
  const set = (i: number, patch: Partial<Requirement>) => save(reqs.map((r, j) => (j === i ? { ...r, ...patch } : r)));
  const toggleLink = (i: number, l: Link) => {
    const links = reqs[i].links ?? [];
    set(i, { links: links.some((x) => sameLink(x, l)) ? links.filter((x) => !sameLink(x, l)) : [...links, l] });
  };
  const add = () => {
    const ids = new Set(reqs.map((r) => r.id));
    let n = reqs.length + 1;
    while (ids.has(`REQ-${String(n).padStart(3, "0")}`)) n++;
    save([...reqs, { id: `REQ-${String(n).padStart(3, "0")}`, title: "", text: "", links: [] }]);
    setSel(reqs.length);
  };

  // Link targets across the project.
  const models = p.project.proj.files.filter((f) => f.kind === "model").map((f) => f.path);
  const tests = p.project.proj.files.filter((f) => f.kind === "test").map((f) => f.path);
  const blockCols = models.flatMap((m) => [...(modelBlocks(p.project, m) ?? new Map())].map(([block, name]) => ({ model: m, block, name })));
  const caseCols = tests.flatMap((t) => (testCases(p.project, t) ?? []).map((c) => ({ test: t, case: c })));
  const status = reqs.map((r) => reqStatus(p.project, r, p.results));
  const missing = (i: number) => status[i].impl === "missing" || status[i].verif === "no tests";
  const r = reqs[sel] as Requirement | undefined;
  const short = (path: string) => path.split("/").pop()!.replace(/\.\w+$/, "");

  const linkLabel = (l: Link) =>
    l.type === "implements"
      ? `implements ${short(l.model)} › ${modelBlocks(p.project, l.model)?.get(l.block) ?? l.block}`
      : `verified by ${short(l.test)} › ${l.case}`;

  return (
    <Stack p="xs" gap="xs" style={{ height: "100%" }} data-testid="requirements-editor">
      <Group justify="space-between" wrap="wrap" gap="xs">
        <Group gap="xs" wrap="nowrap">
          <Text size="sm" fw={700}>{p.path}</Text>
          <Badge variant="light" size="sm">{reqs.length} requirements</Badge>
          <Badge variant="light" size="sm" color="green" data-testid="req-summary">
            {status.filter((s) => s.impl === "implemented").length} implemented · {status.filter((s) => s.verif === "verified").length} verified
          </Badge>
        </Group>
        <Group gap="xs" wrap="nowrap">
          <Checkbox size="xs" label="Highlight missing links" checked={highlight} onChange={(e) => setHighlight(e.currentTarget.checked)} data-testid="req-highlight" />
          <SegmentedControl size="xs" value={view} onChange={(v) => setView(v as "table" | "matrix")} data={[{ value: "table", label: "Requirements" }, { value: "matrix", label: "Traceability matrix" }]} data-testid="req-view" />
          <Button size="xs" onClick={add} data-testid="req-add">Add requirement</Button>
        </Group>
      </Group>
      {undoBar}

      {view === "table" ? (
        <Group align="stretch" wrap="nowrap" gap="xs" style={{ flex: 1, minHeight: 0 }}>
          <div style={{ flex: 1, overflow: "auto" }}>
            <Table highlightOnHover withTableBorder stickyHeader fz="xs" data-testid="req-table">
              <Table.Thead>
                <Table.Tr><Table.Th>ID</Table.Th><Table.Th>Title</Table.Th><Table.Th>Implementation</Table.Th><Table.Th>Verification</Table.Th></Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {reqs.map((x, i) => (
                  <Table.Tr
                    key={i}
                    onClick={() => setSel(i)}
                    onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setSel(i); } }}
                    tabIndex={0}
                    aria-selected={i === sel}
                    style={{ cursor: "pointer", background: i === sel ? "var(--mantine-color-blue-light)" : highlight && missing(i) ? "var(--mantine-color-orange-light)" : undefined }}
                    data-testid={`req-row-${i}`}
                    data-missing={missing(i) || undefined}
                  >
                    <Table.Td>{x.id}</Table.Td>
                    <Table.Td>{x.title || <Text span size="xs" c="dimmed">(untitled)</Text>}</Table.Td>
                    <Table.Td><Badge size="xs" color={COLOR[status[i].impl]} data-testid={`req-impl-${i}`}>{status[i].impl}</Badge></Table.Td>
                    <Table.Td>
                      <Badge size="xs" color={COLOR[status[i].verif]} data-testid={`req-verif-${i}`}>{status[i].verif}</Badge>
                      {status[i].broken > 0 && <Badge size="xs" color="red" ml={4}>{status[i].broken} broken</Badge>}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </div>

          {r && (
            <div style={{ width: 360, flexShrink: 0, overflow: "auto" }} data-testid="req-detail"><Stack gap="xs">
              <Group gap="xs" wrap="nowrap" align="flex-end">
                <TextInput
                  size="xs"
                  label="ID"
                  value={r.id}
                  onChange={(e) => { const id = e.currentTarget.value.trim(); if (id && !reqs.some((x, j) => j !== sel && x.id === id)) set(sel, { id }); }}
                  data-testid="req-id"
                  style={{ width: 100 }}
                />
                <TextInput size="xs" label="Title" value={r.title ?? ""} onChange={(e) => set(sel, { title: e.currentTarget.value })} style={{ flex: 1 }} data-testid="req-title" />
                <ActionIcon variant="subtle" color="red" aria-label={`Delete requirement ${r.id}`} onClick={() => {
                  const prev = reqs, at = sel;
                  save(reqs.filter((_, j) => j !== sel));
                  setSel(Math.max(0, sel - 1));
                  offerUndo({ label: `Deleted requirement ${r.id}`, restore: () => { save(prev); setSel(at); } });
                }}>✕</ActionIcon>
              </Group>
              <Textarea size="xs" label="Description" autosize minRows={3} value={r.text} onChange={(e) => set(sel, { text: e.currentTarget.value })} data-testid="req-text" />
              <Text size="xs" fw={700}>Links</Text>
              {(r.links ?? []).map((l, k) => {
                const ok = linkValid(p.project, l);
                return (
                  <Group key={k} gap={4} wrap="nowrap" data-testid={`req-link-${k}`}>
                    <Button
                      size="compact-xs"
                      variant="subtle"
                      color={ok ? "blue" : "red"}
                      disabled={!ok}
                      onClick={() => (l.type === "implements" ? p.onRevealBlock(l.model, l.block) : p.onOpenCase(l.test, l.case))}
                      style={{ flex: 1 }}
                      justify="flex-start"
                    >
                      {ok ? linkLabel(l) : `⚠ broken: ${linkLabel(l)}`}
                    </Button>
                    {l.type === "verifies" && ok && (
                      <Badge size="xs" color={COLOR[p.results[l.test]?.[l.case]?.verdict === "pass" ? "verified" : p.results[l.test]?.[l.case] ? "failed" : "not run"]}>
                        {p.results[l.test]?.[l.case]?.verdict ?? "not run"}
                      </Badge>
                    )}
                    <ActionIcon size="sm" variant="subtle" aria-label="Remove link" onClick={() => toggleLink(sel, l)}>✕</ActionIcon>
                  </Group>
                );
              })}
              {!(r.links ?? []).length && <Text size="xs" c="dimmed">No links yet.</Text>}
              <Tooltip label={p.pick ? `${short(p.pick.model)} › ${p.pick.name}` : "Select a block in a model first"}>
                <Button
                  size="xs"
                  variant="light"
                  disabled={!p.pick}
                  onClick={() => p.pick && toggleLink(sel, { type: "implements", model: p.pick.model, block: p.pick.block })}
                  data-testid="req-link-block"
                >
                  Link to selected block{p.pick ? ` (${p.pick.name})` : ""}
                </Button>
              </Tooltip>
              <Group gap={4} wrap="nowrap">
                <NativeSelect
                  size="xs"
                  value={caseChoice}
                  onChange={(e) => setCaseChoice(e.currentTarget.value)}
                  data={[{ value: "", label: caseCols.length ? "(choose a test case)" : "(no test cases)" }, ...caseCols.map((c) => ({ value: `${c.test}\n${c.case}`, label: `${short(c.test)} › ${c.case}` }))]}
                  style={{ flex: 1 }}
                  data-testid="req-case-select"
                  aria-label="Test case to link"
                />
                <Button
                  size="xs"
                  variant="light"
                  disabled={!caseChoice}
                  onClick={() => { const [test, c] = caseChoice.split("\n"); toggleLink(sel, { type: "verifies", test, case: c }); setCaseChoice(""); }}
                  data-testid="req-link-case"
                >
                  Link test case
                </Button>
              </Group>
            </Stack></div>
          )}
        </Group>
      ) : (
        <div style={{ flex: 1, overflow: "auto" }}>
          <Table withTableBorder withColumnBorders stickyHeader fz="xs" data-testid="req-matrix">
            <Table.Thead>
              <Table.Tr>
                <Table.Th>Requirement</Table.Th>
                {blockCols.map((b) => (
                  <Table.Th key={b.model + b.block} title={b.model} style={{ writingMode: "vertical-rl", whiteSpace: "nowrap" }}>{short(b.model)} › {b.name}</Table.Th>
                ))}
                {caseCols.map((c) => (
                  <Table.Th key={c.test + c.case} title={`Test case in ${c.test}`} style={{ writingMode: "vertical-rl", whiteSpace: "nowrap", background: "var(--mantine-color-gray-1)" }}>{short(c.test)} › {c.case}</Table.Th>
                ))}
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {reqs.map((x, i) => (
                <Table.Tr key={i} style={highlight && missing(i) ? { background: "var(--mantine-color-orange-light)" } : undefined} data-testid={`matrix-row-${i}`} data-missing={missing(i) || undefined}>
                  <Table.Td style={{ whiteSpace: "nowrap" }}>{x.id} {x.title}</Table.Td>
                  {[
                    ...blockCols.map((b): Link => ({ type: "implements", model: b.model, block: b.block })),
                    ...caseCols.map((c): Link => ({ type: "verifies", test: c.test, case: c.case })),
                  ].map((l) => {
                    const on = (x.links ?? []).some((y) => sameLink(y, l));
                    const key = l.type === "implements" ? `${l.model}:${l.block}` : `${l.test}:${l.case}`;
                    return (
                      <Table.Td
                        key={key}
                        style={{ padding: 0 }}
                        data-testid={`matrix-cell-${i}-${l.type === "implements" ? l.block : l.case}`}
                        data-linked={on || undefined}
                      >
                        <UnstyledButton
                          onClick={() => toggleLink(i, l)}
                          aria-pressed={on}
                          aria-label={`Link ${x.id} ↔ ${key}`}
                          c="blue"
                          style={{ display: "block", width: "100%", minHeight: 28, minWidth: 28, textAlign: "center" }}
                        >
                          {on ? "●" : ""}
                        </UnstyledButton>
                      </Table.Td>
                    );
                  })}
                </Table.Tr>
              ))}
            </Table.Tbody>
          </Table>
          {blockCols.length + caseCols.length === 0 && <Text size="xs" c="dimmed" p="sm">No blocks or test cases in this project yet.</Text>}
        </div>
      )}
    </Stack>
  );
}
