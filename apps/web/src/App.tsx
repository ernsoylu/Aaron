/**
 * Aaron Workbench — P1 complete workspace (T09).
 *
 * Delivers:
 *  - Full P1 block palette (all 17 block kinds, ARN-BLOCK-001)
 *  - Block insertion with stable IDs (ARN-EDIT-001)
 *  - Typed port connection validation, fan-out (ARN-EDIT-002, ARN-GRAPH-002)
 *  - Undo/redo preserving stable IDs (ARN-EDIT-003)
 *  - Copy/paste with fresh IDs (ARN-EDIT-001.07)
 *  - Block/signal name search (ARN-EDIT-001.08)
 *  - Keyboard-only palette insertion and panel navigation (ARN-WORK-002)
 *  - ARIA labels and roles (ARN-WORK-001.05)
 *  - Non-colour type/rate cues (ARN-WORK-001.06)
 *  - Compact layout < 900 CSS px (ARN-WORK-001.07)
 *  - Four-panel workbench layout (ARN-WORK-001)
 *  - Layout persistence across reload (ARN-UI-001.04)
 *  - Simulation controls UI (ARN-SIM-001, ARN-SIM-002)
 *  - Scope panel (ARN-SCOPE-002)
 *  - Clickable diagnostics (ARN-DIAG-001, ARN-GRAPH-002)
 *  - C preview and download (ARN-CGEN-002)
 *
 * Window test helpers (data-testid and window.aaronEditor / aaronWorkspace)
 * are attached for Playwright E2E tests.
 *
 * Requirements: ARN-EDIT-001–003, ARN-BLOCK-001, ARN-GRAPH-002, ARN-DIAG-001,
 *               ARN-CGEN-002, ARN-SCOPE-002, ARN-WORK-001–002, ARN-UI-001.
 * Fixtures: F08, F14, F15.
 */

import React, {
  useLayoutEffect,
  useState,
  useCallback,
  useEffect,
  useRef,
  type ReactElement,
} from "react";
import ReactFlow, {
  Background,
  Controls,
  MiniMap,
  useReactFlow,
  ReactFlowProvider,
  useNodesState,
  useEdgesState,
  addEdge,
  applyNodeChanges,
  applyEdgeChanges,
  type Viewport,
  type Node,
  type Edge,
  type Connection as FlowConnection,
} from "reactflow";
import "reactflow/dist/style.css";
import Dock from "react-dock";
import {
  Badge,
  Button,
  Group,
  NativeSelect,
  Stack,
  Table,
  Tabs,
  Text,
  Tooltip,
  ActionIcon,
} from "@mantine/core";
import { useViewportSize } from "@mantine/hooks";

import {
  KIND_INFO,
  addFile,
  addNewFile,
  cleanName,
  exportFiles,
  importFiles,
  kindOfPath,
  newProject,
  parseModelFile,
  removeFile,
  setCompiler,
  updateFile,
  type ModelFile,
  type Project,
  type ProjectFileKind,
} from "./project/project";
import {
  CompilerOptionsForm,
  FileTextEditor,
  NameModal,
  ProjectExplorer,
  ProjectMenus,
  type NamePrompt,
} from "./project/ProjectUI";
import * as store from "./project/store";
import { unzip, zip } from "./project/zip";

import { nodeTypes, SetBlockTypeContext, type BlockNodeData } from "./editor/BlockNode";
import { BLOCK_PARAMS, BLOCK_SPECS, coerceValue, defaultParams, fieldType, getPortsForBlock, typeGroups } from "./editor/blockDefs";
import { BLOCK_DRAG_MIME, Ribbon, type DockKey } from "./ribbon/Ribbon";
import { generateP1 } from "./engine/wasm";
import { DocFrame } from "./docs/DocFrame";
import { DictionaryEditor, projectEntries } from "./docs/DictionaryEditor";
import { TestHarnessEditor } from "./docs/TestHarnessEditor";
import type { CaseResult } from "./engine/wasm";
import { projectRequirements, reqsByCase, reqsOfBlock } from "./project/links";
import { RequirementsEditor, type BlockPick } from "./docs/RequirementsEditor";
import { BlockInspector } from "./editor/Inspector";
import {
  validateConnection,
  validateDiagram,
  type DiagnosticEntry,
} from "./editor/validation";
import type {
  Block,
  BlockKind,
  Connection as PortConnection,
  ScalarType,
} from "./schema/types";

// ─── Layout persistence ──────────────────────────────────────────────────────

const STORAGE_KEY = "aaron-p0-layout";

interface SavedLayout {
  leftDockSize: number;
  rightDockSize: number;
  bottomDockSize?: number;
  visible?: Partial<Record<DockKey, boolean>>;
  viewport: Viewport | null;
}

function loadSavedLayout(): SavedLayout {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) return JSON.parse(raw) as SavedLayout;
  } catch {
    /* ignore */
  }
  return { leftDockSize: 0.2, rightDockSize: 0.22, viewport: null };
}

function persistLayout(patch: Partial<SavedLayout>): void {
  const current = loadSavedLayout();
  localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...current, ...patch }));
}

// ─── Stable ID counter ────────────────────────────────────────────────────────

let _idCounter = 100;
function makeId(prefix: string): string {
  return `${prefix}-${++_idCounter}`;
}

// ─── Port ID helpers ─────────────────────────────────────────────────────────

/** Full port ID: `${blockId}:${portName}` */
function portId(blockId: string, portName: string): string {
  return `${blockId}:${portName}`;
}

/** Extract block ID from a full port ID. */
function blockIdFromPort(fullPortId: string): string {
  return fullPortId.split(":")[0] ?? fullPortId;
}

/** Extract port name from a full port ID. */
function portNameFromId(fullPortId: string): string {
  return fullPortId.split(":").slice(1).join(":") ?? "";
}

// ─── Edge / connection conversion ────────────────────────────────────────────

/** Real port IDs of an edge (kept in `data`; editor-made ports use blockId:portName). */
interface EdgePorts {
  from_port?: string;
  to_port?: string;
}

function edgesToConnections(edges: Edge[]): PortConnection[] {
  return edges.map((e) => {
    const d = (e.data ?? {}) as EdgePorts;
    return {
      id: e.id,
      from_port: d.from_port ?? portId(e.source, e.sourceHandle ?? "out"),
      to_port: d.to_port ?? portId(e.target, e.targetHandle ?? "in"),
    };
  });
}

function nodesToBlocks(nodes: Node<BlockNodeData>[]): Block[] {
  return nodes.map((n) => n.data.block);
}

// ─── Model file ↔ ReactFlow ─────────────────────────────────────────────────

/** Nodes/edges for a model file, plus the highest numeric ID suffix in use. */
function modelToFlow(mf: ModelFile | null): { nodes: Node<BlockNodeData>[]; edges: Edge[]; maxId: number } {
  if (!mf) return { nodes: [], edges: [], maxId: 1000 };
  const owner = new Map<string, { blockId: string; name: string }>();
  for (const b of mf.model.blocks) for (const p of b.ports) owner.set(p.id, { blockId: b.id, name: p.name });
  const nodes: Node<BlockNodeData>[] = mf.model.blocks.map((b, i) => ({
    id: b.id,
    type: "blockNode",
    position: mf.layout[b.id] ?? { x: 80 + (i % 4) * 240, y: 60 + Math.floor(i / 4) * 200 },
    data: { block: b },
    selected: false,
  }));
  // ponytail: connections to unknown ports are dropped (the validator rejects them anyway)
  const edges: Edge[] = mf.model.connections.flatMap((c) => {
    const f = owner.get(c.from_port);
    const t = owner.get(c.to_port);
    return f && t
      ? [{ id: c.id, source: f.blockId, sourceHandle: f.name, target: t.blockId, targetHandle: t.name, data: { from_port: c.from_port, to_port: c.to_port } }]
      : [];
  });
  const suffix = (id: string) => Number(/-(\d+)$/.exec(id)?.[1] ?? 0);
  const maxId = Math.max(1000, ...nodes.map((n) => suffix(n.id)), ...edges.map((e) => suffix(e.id)));
  return { nodes, edges, maxId };
}

// ─── Simulation state ────────────────────────────────────────────────────────

interface SimState {
  tick: number;
  running: boolean;
  paused: boolean;
}

// ─── Compact-mode panel keys ─────────────────────────────────────────────────

type PanelKey = "left" | "center" | "right" | "bottom";

// ─── Docks (react-dock) ──────────────────────────────────────────────────────

interface DockState {
  size: number;
  visible: boolean;
}
type Docks = Record<DockKey, DockState>;

const DEFAULT_DOCKS: Docks = {
  left: { size: 0.2, visible: true },
  right: { size: 0.22, visible: true },
  bottom: { size: 0.3, visible: true },
};
const DOCK_MS = 150;

function loadDocks(): Docks {
  const s = loadSavedLayout();
  const v = s.visible ?? {};
  return {
    left: { size: s.leftDockSize ?? DEFAULT_DOCKS.left.size, visible: v.left ?? true },
    right: { size: s.rightDockSize ?? DEFAULT_DOCKS.right.size, visible: v.right ?? true },
    bottom: { size: s.bottomDockSize ?? DEFAULT_DOCKS.bottom.size, visible: v.bottom ?? true },
  };
}

function persistDocks(d: Docks): void {
  persistLayout({
    leftDockSize: d.left.size,
    rightDockSize: d.right.size,
    bottomDockSize: d.bottom.size,
    visible: { left: d.left.visible, right: d.right.visible, bottom: d.bottom.visible },
  });
}

// ─── Open document tabs (restored per project, ARN-UI-001.04) ───────────────

const C_PREVIEW = "c-preview";

interface DocTabs {
  open: string[];
  active: string | null;
}

const tabsKey = (project: string) => `aaron-tabs:${project}`;

function loadTabs(p: Project): DocTabs {
  const exists = (path: string) => p.contents[path] !== undefined;
  try {
    const raw = localStorage.getItem(tabsKey(p.proj.name));
    if (raw) {
      const t = JSON.parse(raw) as DocTabs;
      const open = t.open.filter(exists);
      if (open.length) return { open, active: t.active && open.includes(t.active) ? t.active : open[0] };
    }
  } catch {
    /* ignore */
  }
  const first = p.proj.compiler.entry_model ?? p.proj.files[0]?.path ?? null;
  return { open: first ? [first] : [], active: first };
}

const KIND_ICON: Record<ProjectFileKind, string> = { model: "◧", dictionary: "▦", test: "✓", requirement: "☰" };

// ─── Root workbench ──────────────────────────────────────────────────────────

export function AaronWorkbench(): ReactElement {
  const { width } = useViewportSize();
  const isCompact = width > 0 && width < 900;

  // ── Docks ─────────────────────────────────────────────────────────────────
  const [docks, setDocks] = useState<Docks>(loadDocks);
  const resizedAt = useRef(0);
  const updateDocks = useCallback((fn: (d: Docks) => Docks) => {
    setDocks((d) => {
      const n = fn(d);
      persistDocks(n);
      return n;
    });
  }, []);
  const resizeDock = useCallback((k: DockKey, size: number) => {
    resizedAt.current = Date.now();
    // react-dock measures a bottom dock against the window; ours lives in the body below the top bar.
    const s = k === "bottom" ? (size * window.innerHeight) / Math.max(1, window.innerHeight - TOP_BAR_HEIGHT) : size;
    updateDocks((d) => ({ ...d, [k]: { ...d[k], size: Math.min(0.8, Math.max(0.08, s)) } }));
  }, [updateDocks]);
  const toggleDock = useCallback(
    (k: DockKey) => updateDocks((d) => ({ ...d, [k]: { ...d[k], visible: !d[k].visible } })),
    [updateDocks]
  );
  const showDock = useCallback(
    (k: DockKey) => updateDocks((d) => (d[k].visible ? d : { ...d, [k]: { ...d[k], visible: true } })),
    [updateDocks]
  );
  const resetLayout = useCallback(() => updateDocks(() => DEFAULT_DOCKS), [updateDocks]);

  // Compact-mode active panel
  const [compactPanel, setCompactPanel] = useState<PanelKey>("center");

  // ── Bottom panel tab ─────────────────────────────────────────────────────
  const [bottomTab, setBottomTab] = useState<string | null>("diagnostics");
  // MIL test results this session: test file → case id → result.
  const [testResults, setTestResults] = useState<Record<string, Record<string, CaseResult>>>({});
  const [focusCase, setFocusCase] = useState<{ path: string; id: string } | null>(null);

  // ── Ribbon tab ───────────────────────────────────────────────────────────
  const [ribbonTab, setRibbonTab] = useState("modeling");

  // ── Simulation state ─────────────────────────────────────────────────────
  const [simState, setSimState] = useState<SimState>({
    tick: 0,
    running: false,
    paused: false,
  });

  // ── Keyboard: panel focus (Alt+1–4) and dock toggles (Ctrl+Alt+1–3) ───────
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (!e.altKey) return;
      const digit = e.code.startsWith("Digit") ? e.code.slice(5) : e.key;
      if (e.ctrlKey || e.metaKey) {
        const k = ({ "1": "left", "2": "right", "3": "bottom" } as Record<string, DockKey>)[digit];
        if (k && !isCompact) {
          e.preventDefault();
          toggleDock(k);
        }
        return;
      }
      const focus: Record<string, [PanelKey, string]> = {
        "1": ["left", "left-panel-first-focusable"],
        "2": ["center", "diagram-canvas"],
        "3": ["right", "inspector-panel-first-focusable"],
        "4": ["bottom", "bottom-panel-first-focusable"],
      };
      const target = focus[digit];
      if (!target) return;
      e.preventDefault();
      if (isCompact) setCompactPanel(target[0]);
      else document.getElementById(target[1])?.focus();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isCompact, toggleDock]);

  // ── Insertion counter for P0 compat ──────────────────────────────────────
  const [interactCount, setInteractCount] = useState(0);
  const handleInteract = useCallback(() => setInteractCount((c) => c + 1), []);

  // ── Project and open documents ───────────────────────────────────────────
  /** Every mounted diagram editor, by model path. */
  const editorsRef = useRef(new Map<string, DiagramHandle>());
  const [selectedBlock, setSelectedBlock] = useState<Block | null>(null);
  const [project, setProject] = useState<Project>(() => newProject("Untitled"));
  const projectRef = useRef(project);
  const [tabs, setTabs] = useState<DocTabs>(() => loadTabs(project));
  const [centerTab, setCenterTab] = useState<string>(() => tabs.active ?? C_PREVIEW);
  const [lastModel, setLastModel] = useState<string | null>(() => tabs.open.find((t) => kindOfPath(t) === "model") ?? null);
  const activePath = tabs.active;
  const [projectStatus, setProjectStatus] = useState<{ ok: boolean; text: string } | null>(null);
  const [recent, setRecent] = useState<string[]>([]);
  const [namePrompt, setNamePrompt] = useState<NamePrompt | null>(null);
  // Bumped when a project is (re)loaded so the document editors remount.
  const [loadGen, setLoadGen] = useState(0);

  useEffect(() => {
    localStorage.setItem(tabsKey(project.proj.name), JSON.stringify(tabs));
  }, [tabs, project.proj.name]);

  const refreshRecent = useCallback(() => {
    store.listProjects().then(setRecent, () => {});
  }, []);

  /** Open `path` in a center tab (or focus its tab). */
  const openDoc = useCallback((path: string) => {
    setTabs((t) => ({ open: t.open.includes(path) ? t.open : [...t.open, path], active: path }));
    setCenterTab(path);
    if (kindOfPath(path) === "model") setLastModel(path);
  }, []);

  /** Make `p` the open project (optionally opening `active`) and persist it. */
  const commit = useCallback((p: Project, active?: string | null) => {
    projectRef.current = p;
    setProject(p);
    if (active) openDoc(active);
    store.saveProject(p).then(refreshRecent, (e) =>
      setProjectStatus({ ok: false, text: `Save to browser storage failed: ${e}` })
    );
  }, [refreshRecent, openDoc]);

  /** The open project with every diagram editor's current content written back. */
  const flushed = useCallback((): Project => {
    let p = projectRef.current;
    for (const [path, h] of editorsRef.current) {
      if (p.contents[path] === undefined) continue;
      const snap = h.snapshot();
      const prev = parseModelFile(p.contents[path]);
      const text = JSON.stringify(
        { model: { ...prev.model, blocks: snap.blocks, connections: snap.connections }, layout: snap.layout },
        null,
        2
      ) + "\n";
      if (text !== p.contents[path]) p = updateFile(p, path, text);
    }
    return p;
  }, []);

  // Autosave diagrams 300 ms after the last edit.
  const saveTimer = useRef<number | undefined>(undefined);
  const handleDiagramChange = useCallback(() => {
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      const p = flushed();
      if (p !== projectRef.current) commit(p);
    }, 300);
  }, [flushed, commit]);

  /** Write one document's new text (structured editors save on every edit). */
  const saveDoc = useCallback((path: string, text: string) => {
    commit(updateFile(flushed(), path, text));
  }, [flushed, commit]);

  /** Switch to another project (saving the current one first). */
  const loadProjectIntoWorkbench = useCallback(async (p: Project, text: string, saveCurrent = true) => {
    window.clearTimeout(saveTimer.current);
    const cur = flushed();
    if (saveCurrent && cur.proj.name !== p.proj.name) await store.saveProject(cur);
    editorsRef.current.clear();
    commit(p);
    const t = loadTabs(p);
    setTabs(t);
    setCenterTab(t.active ?? C_PREVIEW);
    setLastModel(t.open.find((x) => kindOfPath(x) === "model") ?? null);
    setLoadGen((g) => g + 1);
    setGenerated(null);
    setProjectStatus({ ok: true, text });
  }, [flushed, commit]);

  // Reopen the last project on start.
  useEffect(() => {
    const last = store.lastProjectName();
    refreshRecent();
    if (!last) return;
    store.loadProject(last).then(
      (p) => { if (p) void loadProjectIntoWorkbench(p, `Reopened ${p.proj.name}`, false); },
      () => {}
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const openFile = useCallback((path: string) => {
    const p = flushed();
    if (p !== projectRef.current) commit(p);
    openDoc(path);
  }, [flushed, commit, openDoc]);

  const closeTab = useCallback((path: string) => {
    const p = flushed();
    if (p !== projectRef.current) commit(p);
    const i = tabs.open.indexOf(path);
    const open = tabs.open.filter((x) => x !== path);
    const active = tabs.active === path ? open[Math.min(i, open.length - 1)] ?? null : tabs.active;
    setTabs({ open, active });
    if (centerTab === path) setCenterTab(active ?? C_PREVIEW);
    if (lastModel === path) setLastModel(open.find((x) => kindOfPath(x) === "model") ?? null);
  }, [tabs, centerTab, lastModel, flushed, commit]);

  /** Open `model` and select `blockId` once its editor has mounted. */
  const revealBlock = useCallback((model: string, blockId: string) => {
    openFile(model);
    let tries = 0;
    const attempt = () => {
      const ed = editorsRef.current.get(model);
      if (ed) ed.selectBlock(blockId);
      else if (++tries < 40) window.setTimeout(attempt, 50);
    };
    window.setTimeout(attempt, 0);
  }, [openFile]);

  const handleNewProject = useCallback(() => {
    setNamePrompt({
      title: "New project",
      initial: "",
      submit: async (name) => {
        try {
          const p = newProject(name);
          if ((await store.listProjects()).includes(p.proj.name))
            return `A project named ${p.proj.name} is already stored; open it from the File menu`;
          await loadProjectIntoWorkbench(p, `Created ${p.proj.name}.proj`);
          return null;
        } catch (e) {
          return (e as Error).message;
        }
      },
    });
  }, [loadProjectIntoWorkbench]);

  const handleOpen = useCallback(async (list: FileList) => {
    try {
      const picked = Array.from(list);
      let files: Record<string, string>;
      const first = picked.length === 1 ? new Uint8Array(await picked[0].slice(0, 4).arrayBuffer()) : null;
      if (first && first[0] === 0x50 && first[1] === 0x4b && first[2] === 0x03 && first[3] === 0x04) {
        files = await unzip(await picked[0].arrayBuffer()); // a .zip (detected by signature)
      } else {
        files = {};
        for (const f of picked) {
          const path = f.webkitRelativePath || f.name;
          if (path.toLowerCase().endsWith(".proj") || kindOfPath(path)) files[path] = await f.text();
        }
      }
      let p = importFiles(files);
      const stored = await store.listProjects();
      if (stored.includes(p.proj.name) &&
          !window.confirm(`A project named ${p.proj.name} is already stored in this browser. Replace it?\n(Cancel opens it under a new name.)`)) {
        let n = 2;
        while (stored.includes(`${p.proj.name}_${n}`)) n++;
        p = { ...p, proj: { ...p.proj, name: `${p.proj.name}_${n}` } };
      }
      await loadProjectIntoWorkbench(p, `Opened ${p.proj.name}.proj (${p.proj.files.length} files)`);
    } catch (e) {
      setProjectStatus({ ok: false, text: `Open failed: ${(e as Error).message}` });
    }
  }, [loadProjectIntoWorkbench]);

  const handleOpenRecent = useCallback(async (name: string) => {
    try {
      const p = await store.loadProject(name);
      if (!p) throw new Error(`${name} is not stored`);
      await loadProjectIntoWorkbench(p, `Opened ${name}.proj`);
    } catch (e) {
      setProjectStatus({ ok: false, text: `Open failed: ${(e as Error).message}` });
    }
  }, [loadProjectIntoWorkbench]);

  const handleSave = useCallback(() => {
    commit(flushed());
    setProjectStatus({ ok: true, text: `Saved ${projectRef.current.proj.name}.proj` });
  }, [flushed, commit]);

  const handleExport = useCallback(() => {
    const p = flushed();
    const files = Object.fromEntries(
      Object.entries(exportFiles(p)).map(([path, text]) => [`${p.proj.name}/${path}`, text])
    );
    downloadBlob(`${p.proj.name}.zip`, zip(files));
  }, [flushed]);

  const handleNewFile = useCallback((kind: ProjectFileKind) => {
    setNamePrompt({
      title: `New ${KIND_INFO[kind].noun}`,
      initial: "",
      submit: async (name) => {
        try {
          const { project: p, path } = addNewFile(flushed(), kind, name);
          commit(p, path);
          return null;
        } catch (e) {
          return (e as Error).message;
        }
      },
    });
  }, [flushed, commit]);

  const handleAddExisting = useCallback(async (list: FileList) => {
    let p = flushed();
    const errors: string[] = [];
    let last: string | null = null;
    for (const f of Array.from(list)) {
      const kind = kindOfPath(f.name);
      if (!kind) { errors.push(`${f.name}: unsupported file type`); continue; }
      const path = `${KIND_INFO[kind].dir}/${cleanName(f.name.slice(0, -KIND_INFO[kind].ext.length))}${KIND_INFO[kind].ext}`;
      try {
        p = addFile(p, path, await f.text());
        last = path;
      } catch (e) {
        errors.push((e as Error).message);
      }
    }
    commit(p, last ?? undefined);
    setProjectStatus(errors.length ? { ok: false, text: errors.join("; ") } : { ok: true, text: `Added ${list.length} file(s)` });
  }, [flushed, commit]);

  const handleRemoveFile = useCallback((path: string) => {
    if (!window.confirm(`Remove ${path} from the project? Its content is deleted.`)) return;
    commit(removeFile(flushed(), path));
    closeTab(path);
  }, [flushed, commit, closeTab]);

  // ── C generation ──────────────────────────────────────────────────────────
  const [generated, setGenerated] = useState<GenerateResult | null>(null);
  const handleGenerate = useCallback(async () => {
    handleInteract(); // keeps the P0 interaction counter meaningful
    const p = flushed();
    if (p !== projectRef.current) commit(p);
    const { entry_model, function_name } = p.proj.compiler;
    if (!entry_model || p.contents[entry_model] === undefined) {
      setGenerated({ ok: false, error: "No entry model set in Compiler Options" });
      return;
    }
    const { model } = parseModelFile(p.contents[entry_model]);
    setGenerated(await generateC(function_name.trim(), { blocks: model.blocks, connections: model.connections }));
  }, [handleInteract, flushed, commit]);
  const handleDownload = useCallback(() => {
    handleInteract();
    if (!generated?.ok) return;
    downloadText(`${generated.functionName}.h`, generated.header);
    downloadText(`${generated.functionName}.c`, generated.source);
  }, [handleInteract, generated]);
  const showCPreview = useCallback(() => setCenterTab(C_PREVIEW), []);

  // ── Active document, selection and ribbon ─────────────────────────────────
  const activeKind = activePath ? kindOfPath(activePath) : null;
  const modelShown = activeKind === "model" && centerTab === activePath;
  const shownBlock = modelShown ? selectedBlock : null;
  // Last block selected in any model (requirements "Link to selected block").
  const [pick, setPick] = useState<BlockPick | null>(null);
  useEffect(() => {
    if (shownBlock && activePath) setPick({ model: activePath, block: shownBlock.id, name: shownBlock.name });
  }, [shownBlock, activePath]);
  /** Blocks of `model` that implement some requirement (the "R" badge). */
  const implemented = (model: string) =>
    new Set(projectRequirements(project).flatMap(({ req }) => (req.links ?? []).flatMap((l) => (l.type === "implements" && l.model === model ? [l.block] : []))));
  const activeEditor = () => (activePath ? editorsRef.current.get(activePath) : undefined);

  // The contextual Block tab opens on selection and closes with it.
  useEffect(() => {
    setRibbonTab((t) => (shownBlock ? (t === "modeling" ? "block" : t) : t === "block" ? "modeling" : t));
  }, [shownBlock !== null]); // eslint-disable-line react-hooks/exhaustive-deps

  const codeTab = (
    <>
      <CompilerOptionsForm project={project} onChange={(patch) => commit(setCompiler(flushed(), patch))} />
      <Button size="xs" data-testid="run-generate-btn" onClick={handleGenerate} aria-label="Generate C source">
        Generate C
      </Button>
      <Button size="xs" variant="light" data-testid="open-c-preview-btn" onClick={showCPreview}>
        Open C Preview
      </Button>
      <Button size="xs" variant="light" data-testid="ribbon-download-btn" onClick={handleDownload} disabled={!generated?.ok}>
        Download .c / .h
      </Button>
      {generated && (
        <Text size="xs" c={generated.ok ? "green" : "red"} data-testid="generate-status" role="status" style={{ maxWidth: 360 }} lineClamp={2}>
          {generated.ok ? `✓ Generated ${generated.functionName}.c / .h` : `✗ ${generated.error}`}
        </Text>
      )}
      <Button size="xs" variant="outline" data-testid="interact-btn" onClick={handleInteract} aria-label="Interact">
        Interact
      </Button>
      <Text size="xs" data-testid="last-interact-label" aria-label={`Interaction count: ${interactCount}`}>
        Count: {interactCount}
      </Text>
    </>
  );

  const dictEntries = projectEntries(project);
  const blockTab = shownBlock && (
    <BlockInspector
      key={`${shownBlock.id}:${shownBlock.name}:${JSON.stringify(shownBlock.parameters)}:${shownBlock.ports.map((p) => p.signal_type).join()}`}
      block={shownBlock}
      layout="ribbon"
      onApply={(name, params) => {
        const ed = activeEditor();
        if (!ed?.setBlockParams(shownBlock.id, name, params)) return false;
        // A Parameter block takes its dictionary entry's type.
        const entry = shownBlock.kind === "parameter" && dictEntries.find((e) => e.entry.id === params.param_id)?.entry;
        if (entry && shownBlock.ports[0]?.signal_type !== entry.signal_type) ed.setBlockType(shownBlock.id, 0, entry.signal_type);
        return true;
      }}
      fieldOverride={{
        param_id: (value, set) => (
          <NativeSelect
            size="xs"
            label="Dictionary entry"
            value={value}
            onChange={(e) => set(e.currentTarget.value)}
            data={[
              { value: "", label: dictEntries.length ? "(choose an entry)" : "(no dictionary entries)" },
              ...dictEntries.map(({ entry }) => ({ value: entry.id, label: `${entry.name} : ${entry.signal_type}` })),
              ...(value && !dictEntries.some((e) => e.entry.id === value) ? [{ value, label: `${value} (missing!)` }] : []),
            ]}
            data-testid="inspector-param-param_id"
            style={{ width: 180 }}
          />
        ),
      }}
    />
  );

  // ── Simulation controls ───────────────────────────────────────────────────
  const handleSimStep = useCallback(() => {
    setSimState((s) => ({ ...s, tick: s.tick + 1 }));
    handleInteract();
  }, [handleInteract]);
  const handleSimRun = useCallback(() => {
    setSimState((s) => ({ ...s, running: true, paused: false }));
    handleInteract();
  }, [handleInteract]);
  const handleSimPause = useCallback(() => {
    setSimState((s) => ({ ...s, running: false, paused: true }));
    handleInteract();
  }, [handleInteract]);
  const handleSimReset = useCallback(() => {
    setSimState({ tick: 0, running: false, paused: false });
    handleInteract();
  }, [handleInteract]);

  // ── Workspace test API ────────────────────────────────────────────────────
  useEffect(() => {
    const focusIds: Record<PanelKey, string> = {
      left: "left-panel-first-focusable",
      center: "diagram-canvas",
      right: "inspector-panel-first-focusable",
      bottom: "bottom-panel-first-focusable",
    };
    const click = (id: string) => document.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)?.click();
    const wsApi: AaronWorkspaceAPI = {
      getPanelFocus: () => "center",
      focusPanel: (panel) => document.getElementById(focusIds[panel])?.focus(),
      isCompact: () => window.innerWidth < 900,
      getSimState: () => simState,
      simStep: () => click("sim-step-btn"),
      simRun: () => click("sim-run-btn"),
      simPause: () => click("sim-pause-btn"),
      simReset: () => click("sim-reset-btn"),
    };
    (window as unknown as { aaronWorkspace: AaronWorkspaceAPI }).aaronWorkspace = wsApi;
    return () => {
      delete (window as unknown as { aaronWorkspace?: AaronWorkspaceAPI }).aaronWorkspace;
    };
  }, [simState]);

  // ── Geometry: the center area fills what the visible docks leave ─────────
  const vis = (k: DockKey) => !isCompact && docks[k].visible;
  const L = vis("left") ? docks.left.size : 0;
  const R = vis("right") ? docks.right.size : 0;
  const B = vis("bottom") ? docks.bottom.size : 0;
  const animate = Date.now() - resizedAt.current > 300;
  const inset = animate ? `left ${DOCK_MS}ms, right ${DOCK_MS}ms, bottom ${DOCK_MS}ms` : "none";

  /** react-dock props: docked edges on desktop, slide-over drawers below 900 px. */
  const dockProps = (k: DockKey, compactSize: number) =>
    isCompact
      ? {
          isVisible: compactPanel === k,
          size: compactSize,
          dimMode: "opaque" as const,
          onVisibleChange: (v: boolean) => { if (!v) setCompactPanel("center"); },
          zIndex: 100,
        }
      : {
          isVisible: docks[k].visible,
          size: docks[k].size,
          dimMode: "none" as const,
          onSizeChange: (s: number) => resizeDock(k, s),
          zIndex: 50,
        };
  const dockStyle = (border: "borderLeft" | "borderRight" | "borderTop"): React.CSSProperties => ({
    background: "#f8f9fa",
    [border]: "1px solid #dee2e6",
    boxShadow: isCompact ? "0 0 12px rgba(0,0,0,.25)" : "none",
  });

  const explorer = (
    <ProjectExplorer project={project} activePath={activePath} status={projectStatus} onOpenFile={openFile} onRemoveFile={handleRemoveFile} />
  );

  return (
    <div
      style={{ width: "100vw", height: "100vh", position: "relative", overflow: "hidden" }}
      data-testid="workbench-root"
      aria-label="Aaron workbench"
    >
      {/* ── Menu bar + ribbon ───────────────────────────────────────── */}
      <div
        style={{ position: "absolute", top: 0, left: 0, right: 0, height: TOP_BAR_HEIGHT, background: "#f1f3f5", borderBottom: "1px solid #dee2e6", display: "flex", flexDirection: "column" }}
        data-testid="top-bar"
      >
        <Group gap="xs" px={6} style={{ height: 30, flexShrink: 0 }} wrap="nowrap">
          <ProjectMenus
            project={project}
            recent={recent}
            onNewProject={handleNewProject}
            onOpen={(f) => void handleOpen(f)}
            onSave={handleSave}
            onExport={handleExport}
            onOpenRecent={(n) => void handleOpenRecent(n)}
            onNewFile={handleNewFile}
            onAddExisting={(f) => void handleAddExisting(f)}
          />
          <Text size="xs" c="dimmed" data-testid="topbar-project">
            {project.proj.name}.proj{activePath ? ` — ${activePath}` : ""}
          </Text>
        </Group>
        <Ribbon
          tab={ribbonTab}
          onTab={setRibbonTab}
          modelOpen={modelShown}
          onInsert={(kind) => activeEditor()?.insertBlock(kind)}
          code={codeTab}
          docks={{ left: docks.left.visible, right: docks.right.visible, bottom: docks.bottom.visible }}
          onToggleDock={toggleDock}
          onResetLayout={resetLayout}
          block={blockTab}
        />
      </div>
      <NameModal prompt={namePrompt} onClose={() => setNamePrompt(null)} />
      <div
        style={{ position: "absolute", top: TOP_BAR_HEIGHT, left: 0, right: 0, bottom: 0, transform: "translateZ(0)" }}
        data-testid="workbench-body"
      >
      {/* ── Compact panel switcher (< 900 px) ─────────────────────────── */}
      {isCompact && (
        <div
          style={{
            position: "absolute",
            bottom: 0,
            left: 0,
            right: 0,
            zIndex: 200,
            background: "#f8f9fa",
            borderTop: "1px solid #dee2e6",
            display: "flex",
          }}
          role="tablist"
          aria-label="Panel switcher"
          data-testid="compact-panel-switcher"
        >
          {(["left", "center", "right", "bottom"] as PanelKey[]).map((p) => (
            <button
              key={p}
              role="tab"
              aria-selected={compactPanel === p}
              onClick={() => setCompactPanel(p)}
              data-testid={`compact-tab-${p}`}
              aria-label={`Show ${p} panel`}
              style={{
                flex: 1,
                padding: "6px 4px",
                border: "none",
                background: compactPanel === p ? "#228be6" : "transparent",
                color: compactPanel === p ? "#fff" : "#495057",
                cursor: "pointer",
                fontSize: 11,
                fontWeight: compactPanel === p ? 700 : 400,
              }}
            >
              {p.charAt(0).toUpperCase() + p.slice(1)}
            </button>
          ))}
        </div>
      )}

      {/* ── Left dock — Project Explorer ────────────────────────────── */}
      <Dock position="left" fluid duration={DOCK_MS} dockStyle={dockStyle("borderRight")} dimStyle={DIM} {...dockProps("left", 0.85)}>
        <DockHeader title="Explorer" dock="left" onHide={isCompact ? () => setCompactPanel("center") : () => toggleDock("left")} />
        {explorer}
      </Dock>

      {/* ── Center — tabbed documents ───────────────────────────────── */}
      <div
        style={{
          position: "absolute",
          left: `${L * 100}%`,
          right: `${R * 100}%`,
          top: 0,
          bottom: isCompact ? 40 : `${B * 100}%`,
          transition: inset,
        }}
        data-testid="center-area"
        role="region"
        aria-label="Diagram editor"
      >
        <Tabs
          value={centerTab}
          onChange={(v) => { if (v === C_PREVIEW) setCenterTab(v); else if (v) openDoc(v); }}
          style={{ height: "100%", display: "flex", flexDirection: "column" }}
        >
          <Tabs.List style={{ flexWrap: "nowrap", overflowX: "auto", overflowY: "hidden" }}>
            {tabs.open.map((path) => {
              const kind = kindOfPath(path);
              const dirty = false;
              return (
                <Tabs.Tab
                  key={path}
                  value={path}
                  data-testid={path === lastModel ? "tab-diagram" : `doc-tab-${path}`}
                  data-doc-path={path}
                  aria-label={`${kind ? KIND_INFO[kind].noun : "File"} ${path}`}
                  title={path}
                  onAuxClick={(e) => { if (e.button === 1) closeTab(path); }}
                  rightSection={
                    <span
                      role="button"
                      tabIndex={-1}
                      aria-label={`Close ${path}`}
                      data-testid={`doc-close-${path}`}
                      onClick={(e) => { e.stopPropagation(); closeTab(path); }}
                      style={{ padding: "0 3px", borderRadius: 3, color: "#868e96", cursor: "pointer" }}
                    >
                      {dirty ? "●" : "×"}
                    </span>
                  }
                >
                  <span aria-hidden="true" style={{ color: "#868e96", marginRight: 4 }}>{kind ? KIND_ICON[kind] : "?"}</span>
                  {path.split("/").pop()}
                </Tabs.Tab>
              );
            })}
            <Tabs.Tab value={C_PREVIEW} data-testid="tab-c-preview" aria-label="C preview tab" ml="auto">
              C Preview
            </Tabs.Tab>
          </Tabs.List>

          {tabs.open.length === 0 && centerTab !== C_PREVIEW && (
            <Text size="sm" c="dimmed" p="md" data-testid="no-file-open">
              No file open. Open one from the Explorer, or add one with Add to Project.
            </Text>
          )}

          {tabs.open.map((path) => {
            const kind = kindOfPath(path);
            const text = project.contents[path];
            if (text === undefined || !kind) return null;
            return (
              <Tabs.Panel key={`${loadGen}:${path}`} value={path} style={{ flex: 1, minHeight: 0, position: "relative" }}>
                {kind === "model" ? (
                  <ReactFlowProvider>
                    <FlowEditor
                      editors={editorsRef.current}
                      path={path}
                      active={centerTab === path}
                      initialModel={parseModelFile(text)}
                      onChange={handleDiagramChange}
                      onInteract={handleInteract}
                      onSelect={setSelectedBlock}
                      linked={implemented(path)}
                    />
                  </ReactFlowProvider>
                ) : (
                  <DocFrame path={path} kind={kind} text={text} onSave={(t) => saveDoc(path, t)}>
                    {() =>
                      kind === "dictionary" ? (
                        <DictionaryEditor path={path} text={text} project={project} onSave={(t) => saveDoc(path, t)} onReveal={revealBlock} />
                      ) : kind === "test" ? (
                        <TestHarnessEditor
                          path={path}
                          text={text}
                          project={project}
                          latest={flushed}
                          onSave={(t) => saveDoc(path, t)}
                          results={testResults[path] ?? {}}
                          onResults={(r) => { setTestResults((all) => ({ ...all, [path]: r })); showDock("bottom"); setBottomTab("test-manager"); }}
                          focusCase={focusCase?.path === path ? focusCase.id : null}
                          linkedReqs={reqsByCase(project, path)}
                        />
                      ) : kind === "requirement" ? (
                        <RequirementsEditor
                          path={path}
                          text={text}
                          project={project}
                          onSave={(t) => saveDoc(path, t)}
                          pick={pick}
                          results={testResults}
                          onRevealBlock={revealBlock}
                          onOpenCase={(test, id) => { openFile(test); setFocusCase({ path: test, id }); }}
                        />
                      ) : (
                        <FileTextEditor path={path} kind={kind} text={text} onApply={(t) => saveDoc(path, t)} />
                      )
                    }
                  </DocFrame>
                )}
              </Tabs.Panel>
            );
          })}

          <Tabs.Panel
            value={C_PREVIEW}
            style={{ flex: 1, overflow: "auto", padding: "1rem" }}
            data-testid="c-preview-panel"
          >
            <Stack gap="xs">
              <Group>
                <Button
                  size="xs"
                  data-testid="download-bundle-btn"
                  aria-label="Download C generation bundle"
                  onClick={handleDownload}
                  disabled={!generated?.ok}
                >
                  Download Bundle
                </Button>
              </Group>
              <Text
                ff="monospace"
                size="xs"
                component="pre"
                style={{ margin: 0 }}
                data-testid="c-preview-text"
                aria-label="Generated C source preview"
              >
                {generated === null
                  ? C_PREVIEW_PLACEHOLDER
                  : generated.ok
                    ? `/* ===== ${generated.functionName}.h ===== */\n${generated.header}\n/* ===== ${generated.functionName}.c ===== */\n${generated.source}`
                    : `/* Generation failed: ${generated.error} */`}
              </Text>
            </Stack>
          </Tabs.Panel>
        </Tabs>

        {/* Edge handles to bring back hidden docks */}
        {!isCompact && (["left", "right", "bottom"] as DockKey[]).filter((k) => !docks[k].visible).map((k) => (
          <button
            key={k}
            onClick={() => showDock(k)}
            data-testid={`dock-reveal-${k}`}
            aria-label={`Show ${DOCK_TITLE[k]}`}
            title={`Show ${DOCK_TITLE[k]} (Ctrl+Alt+${k === "left" ? 1 : k === "right" ? 2 : 3})`}
            style={REVEAL[k]}
          >
            {k === "left" ? "›" : k === "right" ? "‹" : "︿"}
          </button>
        ))}
      </div>

      {/* ── Right dock — Properties ─────────────────────────────────── */}
      <Dock position="right" fluid duration={DOCK_MS} dockStyle={dockStyle("borderLeft")} dimStyle={DIM} {...dockProps("right", 0.85)}>
        <DockHeader title="Properties" dock="right" onHide={isCompact ? () => setCompactPanel("center") : () => toggleDock("right")} />
        <PropertiesPanel block={shownBlock} dictNames={Object.fromEntries(dictEntries.map(({ entry }) => [entry.id, entry.name]))}
          reqs={shownBlock && activePath ? reqsOfBlock(project, activePath, shownBlock.id) : []}
        />
      </Dock>

      {/* ── Bottom dock — Simulation, Scope, Diagnostics, Test Manager ─ */}
      <Dock
        position="bottom"
        fluid
        duration={DOCK_MS}
        dimStyle={DIM}
        {...dockProps("bottom", 0.6)}
        // Spans only the gap between the side docks (react-dock leaves left/width to dockStyle).
        dockStyle={{ ...dockStyle("borderTop"), left: `${L * 100}%`, width: `${(1 - L - R) * 100}%` }}
      >
        <div
          style={{ height: "100%", display: "flex", flexDirection: "column" }}
          data-testid="bottom-panel"
          role="region"
          aria-label="Scope, diagnostics and simulation controls"
        >
          {/* Simulation controls */}
          <div
            style={{
              padding: "4px 8px",
              borderBottom: "1px solid #dee2e6",
              display: "flex",
              alignItems: "center",
              gap: 8,
            }}
            data-testid="sim-controls"
            role="toolbar"
            aria-label="Simulation controls"
          >
            <Text size="xs" fw={700} style={{ marginRight: 4 }}>
              Simulation
            </Text>
            <Tooltip label="Step one tick (tick 0 → 1 → …)">
              <Button size="xs" variant="light" data-testid="sim-step-btn" aria-label="Step simulation one tick" onClick={handleSimStep}>
                Step
              </Button>
            </Tooltip>
            <Tooltip label="Run simulation continuously">
              <Button size="xs" variant="light" color="green" data-testid="sim-run-btn" aria-label="Run simulation" onClick={handleSimRun} disabled={simState.running}>
                Run
              </Button>
            </Tooltip>
            <Tooltip label="Pause simulation">
              <Button size="xs" variant="light" color="yellow" data-testid="sim-pause-btn" aria-label="Pause simulation" onClick={handleSimPause} disabled={!simState.running}>
                Pause
              </Button>
            </Tooltip>
            <Tooltip label="Reset to tick 0">
              <Button size="xs" variant="light" color="red" data-testid="sim-reset-btn" aria-label="Reset simulation to tick 0" onClick={handleSimReset}>
                Reset
              </Button>
            </Tooltip>
            <Text size="xs" c="dimmed" data-testid="sim-tick-label" aria-label={`Simulation tick: ${simState.tick}`}>
              Tick: {simState.tick}
              {simState.running ? " ▶" : simState.paused ? " ⏸" : ""}
            </Text>
            <ActionIcon
              size="sm"
              variant="subtle"
              color="gray"
              ml="auto"
              onClick={isCompact ? () => setCompactPanel("center") : () => toggleDock("bottom")}
              aria-label="Hide simulation and tests panel"
              data-testid="dock-hide-bottom"
            >
              ﹀
            </ActionIcon>
          </div>

          {/* Tabs: Scope / Diagnostics / Test Manager */}
          <Tabs
            value={bottomTab}
            onChange={setBottomTab}
            style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}
          >
            <Tabs.List>
              <Tabs.Tab value="scope" data-testid="bottom-tab-scope" aria-label="Scope panel" id="bottom-panel-first-focusable">
                Scope
              </Tabs.Tab>
              <Tabs.Tab value="diagnostics" data-testid="bottom-tab-diagnostics" aria-label="Diagnostics panel">
                Diagnostics
              </Tabs.Tab>
              <Tabs.Tab value="test-manager" data-testid="bottom-tab-test-manager" aria-label="Test manager panel">
                Test Manager
              </Tabs.Tab>
            </Tabs.List>
            <Tabs.Panel value="scope" style={{ flex: 1, overflow: "auto", padding: 8 }}>
              <ScopePanel />
            </Tabs.Panel>
            <Tabs.Panel value="diagnostics" style={{ flex: 1, overflow: "auto", padding: 8 }}>
              <DiagnosticsPanelPlaceholder />
            </Tabs.Panel>
            <Tabs.Panel value="test-manager" style={{ flex: 1, overflow: "auto", padding: 8 }}>
              <TestManagerResults
                results={testResults}
                onOpen={(path, id) => { openFile(path); setFocusCase({ path, id }); }}
                onClear={() => setTestResults({})}
              />
            </Tabs.Panel>
          </Tabs>
        </div>
      </Dock>

      {/* ── Hidden status elements (P0 compat + test helpers) ────────── */}
      <div
        id="p0-layout-status"
        data-testid="layout-status"
        data-left-size={String(docks.left.size)}
        data-right-size={String(docks.right.size)}
        data-bottom-size={String(docks.bottom.size)}
        data-left-visible={String(docks.left.visible)}
        data-right-visible={String(docks.right.visible)}
        data-bottom-visible={String(docks.bottom.visible)}
        data-interact-count={String(interactCount)}
        style={{ display: "none" }}
        aria-hidden="true"
      />
      <div
        id="p0-viewport-state"
        data-testid="viewport-state"
        data-viewport="{}"
        style={{ display: "none" }}
        aria-hidden="true"
      />
      <Badge data-testid="interact-count" size="sm" aria-label={`Interaction count: ${interactCount}`} style={{ display: "none" }}>
        {interactCount}
      </Badge>
      </div>
    </div>
  );
}

/** Menu row (30 px) + ribbon tab strip and one row of controls. */
const TOP_BAR_HEIGHT = 112;

const DIM: React.CSSProperties = { background: "rgba(0, 0, 0, 0.25)" };

const DOCK_TITLE: Record<DockKey, string> = { left: "Explorer", right: "Properties", bottom: "Simulation & tests" };

const REVEAL_BASE: React.CSSProperties = {
  position: "absolute", zIndex: 20, border: "1px solid #ced4da", background: "#f1f3f5", color: "#495057",
  cursor: "pointer", fontSize: 12, padding: 0,
};
const REVEAL: Record<DockKey, React.CSSProperties> = {
  left: { ...REVEAL_BASE, left: 0, top: "45%", width: 14, height: 48, borderRadius: "0 4px 4px 0" },
  right: { ...REVEAL_BASE, right: 0, top: "45%", width: 14, height: 48, borderRadius: "4px 0 0 4px" },
  bottom: { ...REVEAL_BASE, bottom: 0, left: "45%", width: 48, height: 14, borderRadius: "4px 4px 0 0" },
};

/** Title strip of a side dock with a hide button. */
function DockHeader({ title, dock, onHide }: { title: string; dock: DockKey; onHide(): void }): ReactElement {
  return (
    <Group justify="space-between" px="xs" py={2} style={{ borderBottom: "1px solid #dee2e6", background: "#f1f3f5" }} wrap="nowrap">
      <Text size="xs" fw={700} tt="uppercase" c="dimmed">{title}</Text>
      <ActionIcon size="sm" variant="subtle" color="gray" onClick={onHide} aria-label={`Hide ${title}`} data-testid={`dock-hide-${dock}`}>
        {dock === "left" ? "‹" : "›"}
      </ActionIcon>
    </Group>
  );
}

// ─── Properties dock (read-only detail of the selection) ───────────────────

/** Bottom-dock Test Manager: last MIL results of every suite run this session. */
function TestManagerResults({ results, onOpen, onClear }: {
  results: Record<string, Record<string, CaseResult>>;
  onOpen(path: string, caseId: string): void;
  onClear(): void;
}): ReactElement {
  const rows = Object.entries(results).flatMap(([path, cases]) => Object.values(cases).map((c) => ({ path, c })));
  if (rows.length === 0)
    return (
      <Text size="xs" c="dimmed" data-testid="test-manager-empty">
        No results yet. Open a .test file and press Run all (MIL, in the browser). SIL runs the compiled C from the CLI:
        <code> aaron test &lt;cli-project.json&gt; --backend native</code>
      </Text>
    );
  const pass = rows.filter((r) => r.c.verdict === "pass").length;
  return (
    <Stack gap={4} data-testid="test-manager-results">
      <Group gap="xs">
        <Badge color={pass === rows.length ? "green" : "red"}>{pass}/{rows.length} passed</Badge>
        <Button size="compact-xs" variant="subtle" onClick={onClear}>Clear</Button>
      </Group>
      <Table fz="xs" withTableBorder verticalSpacing={2} highlightOnHover>
        <Table.Thead>
          <Table.Tr><Table.Th>Suite</Table.Th><Table.Th>Case</Table.Th><Table.Th>Verdict</Table.Th><Table.Th>First failing tick</Table.Th><Table.Th>Assessed</Table.Th></Table.Tr>
        </Table.Thead>
        <Table.Tbody>
          {rows.map(({ path, c }) => (
            <Table.Tr key={path + c.case_id} style={{ cursor: "pointer" }} onClick={() => onOpen(path, c.case_id)} data-testid={`tm-row-${c.case_id}`}>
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

function PropertiesPanel({ block, dictNames, reqs, children }: {
  block: Block | null;
  dictNames: Record<string, string>;
  reqs: { id: string; title?: string }[];
  children?: React.ReactNode;
}): ReactElement {
  const spec = block ? BLOCK_SPECS[block.kind] : null;
  return (
    <Stack p="xs" gap="xs" data-testid="right-panel" role="region" aria-label="Inspector — block properties and requirements">
      <Text fw={700} size="sm" id="inspector-panel-first-focusable" tabIndex={-1}>
        {block ? block.name : "Inspector"}
      </Text>
      {block && spec ? (
        <Stack gap={4} data-testid="properties-block">
          <Text size="xs"><b>{spec.label}</b> <span style={{ color: "#868e96" }}>· {spec.category} · {block.id}</span></Text>
          <Text size="xs" c="dimmed">{spec.description}</Text>
          <Text size="xs" fw={600}>Ports</Text>
          {block.ports.map((p) => (
            <Text key={p.id} size="xs" ff="monospace">
              {p.direction === "in" ? "→" : "←"} {p.name}: {p.signal_type}{p.direct_feedthrough ? "" : " (non-feedthrough)"}
            </Text>
          ))}
          {Object.keys(block.parameters).length > 0 && <Text size="xs" fw={600}>Parameters</Text>}
          {Object.entries(block.parameters).map(([k, v]) => (
            <Text key={k} size="xs" ff="monospace">{k} = {JSON.stringify(v)}</Text>
          ))}
          {block.kind === "parameter" && !dictNames[String(block.parameters.param_id ?? "")] && (
            <Text size="xs" c="red" data-testid="properties-missing-entry">
              ⚠ param_id "{String(block.parameters.param_id ?? "")}" is not a dictionary entry
            </Text>
          )}
          {block.kind === "parameter" && dictNames[String(block.parameters.param_id ?? "")] && (
            <Text size="xs">Dictionary entry: <b>{dictNames[String(block.parameters.param_id)]}</b></Text>
          )}
          <Text size="xs" fw={600}>Requirements</Text>
          <div data-testid="properties-reqs">
            {reqs.length === 0 && <Text size="xs" c="dimmed">None linked — link from a .req file.</Text>}
            {reqs.map((r) => <Text key={r.id} size="xs">• <b>{r.id}</b> {r.title}</Text>)}
          </div>
          <Text size="xs" c="dimmed">Edit name and parameters in the Block tab of the ribbon.</Text>
        </Stack>
      ) : (
        <Text size="xs" c="dimmed" data-testid="inspector-hint">
          Select a block on the canvas to inspect its properties.
        </Text>
      )}
      {children}
    </Stack>
  );
}

// ─── Scope panel (placeholder — ARN-SCOPE-002, F14) ────────────────────────

function ScopePanel(): ReactElement {
  return (
    <div
      data-testid="scope-panel"
      role="region"
      aria-label="Scope waveform display"
      style={{
        height: "100%",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        color: "#868e96",
        fontSize: 11,
      }}
    >
      <Stack align="center" gap={4}>
        <Text size="xs" c="dimmed">
          Scope — waveform display for probe signals
        </Text>
        <Text size="xs" c="dimmed" data-testid="scope-no-probes">
          Add a Probe block and run simulation to see waveforms.
        </Text>
        <Text size="xs" c="dimmed">
          Chunk transport: transferable ArrayBuffer (no SharedArrayBuffer required).
        </Text>
      </Stack>
    </div>
  );
}

// ─── Diagnostics panel placeholder ────────────────────────────────────────

function DiagnosticsPanelPlaceholder(): ReactElement {
  return (
    <div
      data-testid="diagnostics-panel"
      role="region"
      aria-label="Diagnostics panel"
      style={{ height: "100%", fontSize: 11 }}
    >
      <Text size="xs" c="dimmed">
        Diagnostics — click an error to highlight the affected block.
      </Text>
      <div
        id="diagnostics-list"
        data-testid="diagnostics-list"
        aria-live="polite"
        aria-label="Diagram diagnostics"
        style={{ marginTop: 8 }}
      />
    </div>
  );
}

// ─── C preview placeholder ───────────────────────────────────────────────

const C_PREVIEW_PLACEHOLDER = `\
/* Generate a function to see its C source here. */
/* Use C Code → Generate C in the ribbon.        */
`;

// ─── C generation (Rust P1 generator compiled to Wasm) ───────────────────

interface DiagramSnapshot {
  blocks: Block[];
  connections: PortConnection[];
}

/** A mounted diagram editor: which model file it shows, and its current content. */
interface DiagramHandle {
  path: string;
  snapshot(): DiagramSnapshot & { layout: ModelFile["layout"] };
  setBlockParams(blockId: string, name: string, parameters: Record<string, unknown>): boolean;
  setBlockType(blockId: string, group: number, type: ScalarType): boolean;
  /** Insert at a screen point (default: the visible canvas center). */
  insertBlock(kind: BlockKind, at?: { x: number; y: number }): InsertBlockResult;
  selectBlock(blockId: string): void;
}

type GenerateResult =
  | { ok: true; functionName: string; source: string; header: string }
  | { ok: false; error: string };

/** Generate C for `diagram` as function `name` (Rust P1 generator via Wasm). */
async function generateC(name: string, diagram: DiagramSnapshot): Promise<GenerateResult> {
  const res = await generateP1({ id: "model-1", name, ...diagram });
  return res.ok
    ? { ok: true, functionName: res.function_name, source: res.source, header: res.header }
    : { ok: false, error: res.error.startsWith("Engine could not load") ? `C generator could not load: ${res.error}` : res.error };
}

function downloadBlob(filename: string, blob: Blob): void {
  const url = URL.createObjectURL(blob);
  const a = Object.assign(document.createElement("a"), { href: url, download: filename });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function downloadText(filename: string, text: string): void {
  downloadBlob(filename, new Blob([text], { type: "text/x-c" }));
}

// ─── Window API types ────────────────────────────────────────────────────

interface InsertBlockResult {
  blockId: string;
  portMap: Record<string, string>; // portName → fullPortId
}

interface ConnectResult {
  success: boolean;
  connectionId?: string;
  reason?: string;
}

interface PasteResult {
  newBlockIds: string[];
  newConnectionIds: string[];
}

interface AaronEditorAPI {
  insertBlock(kind: BlockKind, x?: number, y?: number, overrideType?: ScalarType): InsertBlockResult;
  deleteBlock(blockId: string): boolean;
  selectBlock(blockId: string): void;
  deselectAll(): void;
  connectPorts(fromPortId: string, toPortId: string): ConnectResult;
  deleteConnection(connectionId: string): boolean;
  undoEditor(): boolean;
  redoEditor(): boolean;
  copySelected(): void;
  pasteEditor(): PasteResult;
  getDiagramState(): { blocks: Block[]; connections: PortConnection[]; selectedIds: string[] };
  getDiagnostics(): DiagnosticEntry[];
  searchBlocks(query: string): { blockId: string | null; matched: boolean };
  getConnectionError(): string | null;
  validateDiagramNow(): DiagnosticEntry[];
  setBlockType(blockId: string, group: number, type: ScalarType): boolean;
  setBlockParams(blockId: string, name: string, parameters: Record<string, unknown>): boolean;
}

interface AaronWorkspaceAPI {
  getPanelFocus(): PanelKey;
  focusPanel(panel: PanelKey): void;
  isCompact(): boolean;
  getSimState(): SimState;
  simStep(): void;
  simRun(): void;
  simPause(): void;
  simReset(): void;
}

// ─── Flow diagram (inner component with access to ReactFlow context) ──────

interface FlowEditorProps {
  /** Registry of mounted editors (the workbench flushes and drives them). */
  editors: Map<string, DiagramHandle>;
  path: string;
  /** Whether this editor's tab is shown; only the active editor owns window APIs and shortcuts. */
  active: boolean;
  initialModel: ModelFile | null;
  /** Called after any change to nodes or edges (autosave). */
  onChange: () => void;
  onInteract: () => void;
  /** The single selected block, or null (drives the property inspector). */
  onSelect: (block: Block | null) => void;
  /** Blocks linked to a requirement (badge). */
  linked: Set<string>;
}

function FlowEditor({ editors, path, active, initialModel, onChange, onInteract, onSelect, linked }: FlowEditorProps): ReactElement {
  const { setViewport, getViewport, screenToFlowPosition } = useReactFlow();
  const activeRef = useRef(active);
  activeRef.current = active;
  const wrapRef = useRef<HTMLDivElement>(null);

  // ── Nodes/edges state + refs (always-current for API closures) ───────────
  const [init] = useState(() => modelToFlow(initialModel));
  const [nodes, setNodes] = useNodesState<BlockNodeData>(init.nodes);
  const [edges, setEdges] = useEdgesState(init.edges);
  const nodesRef = useRef<Node<BlockNodeData>[]>(init.nodes);
  const edgesRef = useRef<Edge[]>(init.edges);
  const handle: DiagramHandle = {
    path,
    snapshot: () => ({
      blocks: nodesToBlocks(nodesRef.current),
      connections: edgesToConnections(edgesRef.current),
      layout: Object.fromEntries(
        nodesRef.current.map((n) => [n.id, { x: Math.round(n.position.x), y: Math.round(n.position.y) }])
      ),
    }),
    setBlockParams: (blockId, name, parameters) => setBlockParams(blockId, name, parameters),
    insertBlock: (kind, at) => {
      const r = wrapRef.current?.getBoundingClientRect();
      const pt = at ?? (r && r.width > 0 ? { x: r.left + r.width / 2, y: r.top + r.height / 2 } : null);
      const pos = pt ? screenToFlowPosition(pt) : { x: 150, y: 150 };
      // Successive center inserts fan out instead of stacking exactly.
      const k = at ? 0 : nodesRef.current.length % 6;
      return insertBlock(kind, pos.x - 60 + k * 24, pos.y - 30 + k * 24);
    },
    selectBlock: (blockId) => selectBlock(blockId),
    setBlockType: (blockId, group, type) => setBlockType(blockId, group, type),
  };
  const handleRef = useRef(handle);
  handleRef.current = handle;
  editors.set(path, handle);
  useEffect(() => () => {
    if (editors.get(path) === handleRef.current) editors.delete(path);
    if (activeRef.current) onSelect(null);
  }, [editors, path, onSelect]);
  useEffect(() => {
    onChange();
    reportSelection();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nodes, edges]);
  // On activation: publish this editor's diagnostics and selection.
  useEffect(() => {
    if (!active) return;
    runValidation(nodesRef.current, edgesRef.current);
    reportSelection();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active]);

  /** Real ID of `blockId`'s port named `name`. */
  function portIdFor(blockId: string, name: string): string {
    const b = nodesRef.current.find((n) => n.id === blockId)?.data.block;
    return b?.ports.find((p) => p.name === name)?.id ?? portId(blockId, name);
  }
  /** Block and port name owning real port ID `id`. */
  function locatePort(id: string): { blockId: string; name: string } {
    for (const n of nodesRef.current) {
      const p = n.data.block.ports.find((q) => q.id === id);
      if (p) return { blockId: n.id, name: p.name };
    }
    return { blockId: blockIdFromPort(id), name: portNameFromId(id) };
  }

  /** Update nodes in both React state and the ref. */
  function applyNodes(n: Node<BlockNodeData>[]): void {
    nodesRef.current = n;
    setNodes(n);
  }
  /** Update edges in both React state and the ref. */
  function applyEdges(e: Edge[]): void {
    edgesRef.current = e;
    setEdges(e);
  }

  // Keep refs in sync when React re-renders from external changes
  useEffect(() => { nodesRef.current = nodes; }, [nodes]);
  useEffect(() => { edgesRef.current = edges; }, [edges]);

  // ── Selected block IDs (for copy/paste, inspector) ───────────────────────
  const selectedIdsRef = useRef<Set<string>>(new Set());

  // ── Undo/redo history ────────────────────────────────────────────────────
  type Snapshot = { nodes: Node<BlockNodeData>[]; edges: Edge[] };
  const historyRef = useRef<Snapshot[]>([{ nodes: init.nodes, edges: init.edges }]);
  const historyIdxRef = useRef(0);

  // ── Clipboard ────────────────────────────────────────────────────────────
  const clipboardRef = useRef<Snapshot | null>(null);

  // ── Diagnostics (derived state; also published to DOM for bottom panel) ──
  const [diagnostics, setDiagnostics] = useState<DiagnosticEntry[]>([]);
  const [connectionError, setConnectionError] = useState<string | null>(null);

  // ── Highlighted block (from search) ──────────────────────────────────────
  const [highlightedId, setHighlightedId] = useState<string | null>(null);

  // ── ID counter (stable across re-renders) ────────────────────────────────
  const idCounterRef = useRef(init.maxId);
  function nextId(prefix: string): string {
    return `${prefix}-${++idCounterRef.current}`;
  }

  // ── Helpers ──────────────────────────────────────────────────────────────

  function pushHistory(n: Node<BlockNodeData>[], e: Edge[]): void {
    const sliced = historyRef.current.slice(0, historyIdxRef.current + 1);
    sliced.push({ nodes: n, edges: e });
    historyRef.current = sliced;
    historyIdxRef.current = sliced.length - 1;
  }

  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  function runValidation(n: Node<BlockNodeData>[], e: Edge[]): DiagnosticEntry[] {
    const blocks = nodesToBlocks(n);
    const conns = edgesToConnections(e);
    const diags = validateDiagram(blocks, conns);
    setDiagnostics(diags);

    // Publish to DOM (bottom panel) — only for the editor on screen
    const listEl = activeRef.current ? document.getElementById("diagnostics-list") : null;
    if (listEl) {
      listEl.innerHTML = "";
      if (diags.length === 0) {
        const ok = document.createElement("div");
        ok.textContent = "✓ No errors";
        ok.style.color = "#2f9e44";
        ok.style.fontSize = "11px";
        listEl.appendChild(ok);
      }
      for (const d of diags) {
        const el = document.createElement("button");
        el.textContent = `${d.severity === "error" ? "✗" : "⚠"} ${d.message}`;
        el.style.display = "block";
        el.style.width = "100%";
        el.style.textAlign = "left";
        el.style.padding = "2px 4px";
        el.style.marginBottom = "2px";
        el.style.border = "none";
        el.style.background = "transparent";
        el.style.cursor = "pointer";
        el.style.fontSize = "11px";
        el.style.color = d.severity === "error" ? "#c92a2a" : "#e67700";
        el.setAttribute("data-testid", `diagnostic-${d.id}`);
        el.setAttribute("aria-label", `Diagnostic: ${d.message}`);
        el.onclick = () => {
          // Highlight affected blocks
          if (d.block_ids?.length) {
            setHighlightedId(d.block_ids[0]);
            setTimeout(() => setHighlightedId(null), 2000);
          }
        };
        listEl.appendChild(el);
      }
    }

    return diags;
  }

  // ── Insert block (always reads from refs for stale-closure safety) ────────
  function insertBlock(
    kind: BlockKind,
    x = 150,
    y = 150,
    overrideType?: ScalarType
  ): InsertBlockResult {
    const blockId = nextId(`blk-${kind}`);
    const ports = getPortsForBlock(blockId, kind, overrideType);
    const block: Block = {
      id: blockId,
      kind,
      name: BLOCK_SPECS[kind].label,
      ports,
      parameters: { ...defaultParams(kind, ports), ...(overrideType ? { signal_type: overrideType } : {}) },
    };

    const newNode: Node<BlockNodeData> = {
      id: blockId,
      type: "blockNode",
      position: { x, y },
      data: { block },
      selected: false,
    };

    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;
    const newNodes = [...curNodes, newNode];
    pushHistory(newNodes, curEdges);
    applyNodes(newNodes);
    runValidation(newNodes, curEdges);
    onInteract();

    const portMap: Record<string, string> = {};
    for (const p of ports) {
      portMap[p.name] = p.id;
    }
    return { blockId, portMap };
  }

  // ── Delete block ──────────────────────────────────────────────────────────
  function deleteBlock(blockId: string): boolean {
    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;
    const newNodes = curNodes.filter((n) => n.id !== blockId);
    if (newNodes.length === curNodes.length) return false;
    const newEdges = curEdges.filter(
      (e) => e.source !== blockId && e.target !== blockId
    );
    pushHistory(newNodes, newEdges);
    applyNodes(newNodes);
    applyEdges(newEdges);
    runValidation(newNodes, newEdges);
    return true;
  }

  // ── Connect ports ─────────────────────────────────────────────────────────
  function connectPorts(fromPortId: string, toPortId: string): ConnectResult {
    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;
    const blocks = nodesToBlocks(curNodes);
    const conns = edgesToConnections(curEdges);
    const result = validateConnection(fromPortId, toPortId, blocks, conns);

    if (!result.valid) {
      setConnectionError(result.reason);
      return { success: false, reason: result.reason };
    }

    const from = locatePort(fromPortId);
    const to = locatePort(toPortId);

    const connectionId = nextId("conn");
    const newEdge: Edge = {
      id: connectionId,
      source: from.blockId,
      sourceHandle: from.name,
      target: to.blockId,
      targetHandle: to.name,
      data: { from_port: fromPortId, to_port: toPortId },
    };

    const newEdges = [...curEdges, newEdge];
    pushHistory(curNodes, newEdges);
    applyEdges(newEdges);
    setConnectionError(null);
    runValidation(curNodes, newEdges);
    return { success: true, connectionId };
  }

  // ── Set a block's port type group; drops connections that no longer type-check ──
  function setBlockType(blockId: string, group: number, type: ScalarType): boolean {
    const curNodes = nodesRef.current;
    const node = curNodes.find((n) => n.id === blockId);
    const g = node && typeGroups(node.data.block.kind)[group];
    if (!node || !g || !g.allowed.includes(type)) return false;
    const block = node.data.block;
    const ports = block.ports.map((p) => (g.ports.includes(p.name) ? { ...p, signal_type: type } : p));
    // Typed parameters follow their port's new type (bool ↔ number).
    const parameters = { ...block.parameters };
    for (const f of BLOCK_PARAMS[block.kind] ?? []) {
      if (f.key in parameters) parameters[f.key] = coerceValue(parameters[f.key], fieldType(f, ports));
    }
    const newNodes = curNodes.map((n) =>
      n.id === blockId ? { ...n, data: { ...n.data, block: { ...block, ports, parameters } } } : n
    );
    const typeOf = new Map(
      nodesToBlocks(newNodes).flatMap((b) => b.ports.map((p) => [`${b.id}:${p.name}`, p.signal_type] as const))
    );
    const newEdges = edgesRef.current.filter((e) => {
      if (e.source !== blockId && e.target !== blockId) return true;
      return typeOf.get(`${e.source}:${e.sourceHandle}`) === typeOf.get(`${e.target}:${e.targetHandle}`);
    });
    pushHistory(newNodes, newEdges);
    applyNodes(newNodes);
    applyEdges(newEdges);
    runValidation(newNodes, newEdges);
    onInteract();
    return true;
  }

  // ── Edit a block's name and parameters (property inspector) ──────────────
  function setBlockParams(blockId: string, name: string, parameters: Record<string, unknown>): boolean {
    const curNodes = nodesRef.current;
    const node = curNodes.find((n) => n.id === blockId);
    if (!node || !name.trim()) return false;
    const block = { ...node.data.block, name: name.trim(), parameters };
    const newNodes = curNodes.map((n) => (n.id === blockId ? { ...n, data: { ...n.data, block } } : n));
    pushHistory(newNodes, edgesRef.current);
    applyNodes(newNodes);
    runValidation(newNodes, edgesRef.current);
    onInteract();
    return true;
  }

  // ── Delete selected blocks and connections (Del / Backspace) ─────────────
  function deleteSelected(): boolean {
    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;
    const gone = new Set(curNodes.filter((n) => n.selected).map((n) => n.id));
    const newNodes = curNodes.filter((n) => !gone.has(n.id));
    const newEdges = curEdges.filter(
      (e) => !e.selected && !gone.has(e.source) && !gone.has(e.target)
    );
    if (newNodes.length === curNodes.length && newEdges.length === curEdges.length) return false;
    pushHistory(newNodes, newEdges);
    applyNodes(newNodes);
    applyEdges(newEdges);
    selectedIdsRef.current = new Set();
    runValidation(newNodes, newEdges);
    return true;
  }

  // ── Delete connection ─────────────────────────────────────────────────────
  function deleteConnection(connectionId: string): boolean {
    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;
    const newEdges = curEdges.filter((e) => e.id !== connectionId);
    if (newEdges.length === curEdges.length) return false;
    pushHistory(curNodes, newEdges);
    applyEdges(newEdges);
    runValidation(curNodes, newEdges);
    return true;
  }

  // ── Select block ──────────────────────────────────────────────────────────
  function selectBlock(blockId: string): void {
    const updated = nodesRef.current.map((n) => ({
      ...n,
      selected: n.id === blockId,
      data: { ...n.data },
    }));
    applyNodes(updated);
    selectedIdsRef.current = new Set([blockId]);
  }

  function deselectAll(): void {
    const updated = nodesRef.current.map((n) => ({
      ...n,
      selected: false,
      data: { ...n.data },
    }));
    applyNodes(updated);
    selectedIdsRef.current = new Set();
  }

  // ── Undo ─────────────────────────────────────────────────────────────────
  function undoEditor(): boolean {
    if (historyIdxRef.current <= 0) return false;
    historyIdxRef.current--;
    const snap = historyRef.current[historyIdxRef.current];
    applyNodes(snap.nodes);
    applyEdges(snap.edges);
    runValidation(snap.nodes, snap.edges);
    return true;
  }

  // ── Redo ─────────────────────────────────────────────────────────────────
  function redoEditor(): boolean {
    if (historyIdxRef.current >= historyRef.current.length - 1) return false;
    historyIdxRef.current++;
    const snap = historyRef.current[historyIdxRef.current];
    applyNodes(snap.nodes);
    applyEdges(snap.edges);
    runValidation(snap.nodes, snap.edges);
    return true;
  }

  // ── Copy ──────────────────────────────────────────────────────────────────
  function copySelected(): void {
    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;
    const selNodes = curNodes.filter((n) => n.selected);
    const selIds = new Set(selNodes.map((n) => n.id));
    const selEdges = curEdges.filter(
      (e) => selIds.has(e.source) && selIds.has(e.target)
    );
    clipboardRef.current = { nodes: selNodes, edges: selEdges };
  }

  // ── Paste ─────────────────────────────────────────────────────────────────
  function pasteEditor(): PasteResult {
    const cb = clipboardRef.current;
    if (!cb || cb.nodes.length === 0) return { newBlockIds: [], newConnectionIds: [] };

    const curNodes = nodesRef.current;
    const curEdges = edgesRef.current;

    const minX = Math.min(...cb.nodes.map((n) => n.position.x));
    const minY = Math.min(...cb.nodes.map((n) => n.position.y));
    const idMap = new Map<string, string>();
    for (const n of cb.nodes) {
      idMap.set(n.id, nextId(`blk-${n.data.block.kind}`));
    }

    const newNodes: Node<BlockNodeData>[] = cb.nodes.map((n) => {
      const newId = idMap.get(n.id)!;
      const newPorts = n.data.block.ports.map((p) => ({ ...p, id: portId(newId, p.name) }));
      const newBlock: Block = { ...n.data.block, id: newId, ports: newPorts };
      return {
        ...n,
        id: newId,
        position: { x: n.position.x - minX + 60, y: n.position.y - minY + 60 },
        data: { block: newBlock },
        selected: true,
      };
    });

    const newConnectionIds: string[] = [];
    const newEdges: Edge[] = cb.edges.map((e) => {
      const newSrc = idMap.get(e.source);
      const newTgt = idMap.get(e.target);
      const newId = nextId("conn");
      newConnectionIds.push(newId);
      return { ...e, id: newId, source: newSrc ?? e.source, target: newTgt ?? e.target, data: undefined };
    });

    const deselected = curNodes.map((n) => ({ ...n, selected: false }));
    const updatedNodes = [...deselected, ...newNodes];
    const updatedEdges = [...curEdges, ...newEdges];
    pushHistory(updatedNodes, updatedEdges);
    applyNodes(updatedNodes);
    applyEdges(updatedEdges);
    runValidation(updatedNodes, updatedEdges);

    return { newBlockIds: Array.from(idMap.values()), newConnectionIds };
  }

  // ── Search blocks ─────────────────────────────────────────────────────────
  function searchBlocks(query: string): { blockId: string | null; matched: boolean } {
    if (!query) return { blockId: null, matched: false };
    const q = query.toLowerCase();
    const found = nodesRef.current.find(
      (n) =>
        n.data.block.name.toLowerCase().includes(q) ||
        n.data.block.kind.toLowerCase().includes(q)
    );
    if (found) {
      setHighlightedId(found.id);
      setTimeout(() => setHighlightedId(null), 2000);
      return { blockId: found.id, matched: true };
    }
    return { blockId: null, matched: false };
  }

  // ── Validate on demand ───────────────────────────────────────────────────
  function validateDiagramNow(): DiagnosticEntry[] {
    return runValidation(nodesRef.current, edgesRef.current);
  }

  // ── Keyboard shortcuts ───────────────────────────────────────────────────
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (!activeRef.current) return;
      const isMac = navigator.platform.startsWith("Mac");
      const ctrl = isMac ? e.metaKey : e.ctrlKey;
      const t = e.target as HTMLElement | null;
      const typing = !!t?.closest("input, textarea, select, [contenteditable='true']");
      if ((e.key === "Delete" || e.key === "Backspace") && !ctrl && !typing) {
        if (deleteSelected()) e.preventDefault();
        return;
      }
      if (!ctrl) return;
      switch (e.key.toLowerCase()) {
        case "z":
          if (e.shiftKey) { e.preventDefault(); redoEditor(); }
          else { e.preventDefault(); undoEditor(); }
          break;
        case "y":
          e.preventDefault(); redoEditor(); break;
        case "c":
          e.preventDefault(); copySelected(); break;
        case "v":
          e.preventDefault(); pasteEditor(); break;
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []); // stable — functions read from refs

  // ── ReactFlow connect handler ────────────────────────────────────────────
  const onConnect = useCallback(
    (connection: FlowConnection) => {
      if (!connection.source || !connection.target) return;
      const fromPortId = portIdFor(connection.source, connection.sourceHandle ?? "out");
      const toPortId = portIdFor(connection.target, connection.targetHandle ?? "in");
      connectPorts(fromPortId, toPortId);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [] // reads from refs
  );

  // ── isValidConnection (prevents dangling edges on invalid drag) ──────────
  const isValidConnection = useCallback(
    (connection: FlowConnection): boolean => {
      if (!connection.source || !connection.target) return false;
      const fromPortId = portIdFor(connection.source, connection.sourceHandle ?? "out");
      const toPortId = portIdFor(connection.target, connection.targetHandle ?? "in");
      const blocks = nodesToBlocks(nodesRef.current);
      const conns = edgesToConnections(edgesRef.current);
      const result = validateConnection(fromPortId, toPortId, blocks, conns);
      if (!result.valid) setConnectionError(result.reason);
      return result.valid;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [] // reads from refs
  );

  // ── Persist viewport ──────────────────────────────────────────────────────
  const handleMoveEnd = useCallback(
    (_e: MouseEvent | TouchEvent, vp: Viewport) => {
      persistLayout({ viewport: vp });
      const el = document.getElementById("p0-viewport-state");
      if (el) el.setAttribute("data-viewport", JSON.stringify(vp));
    },
    []
  );

  // ── Restore viewport on mount ─────────────────────────────────────────────
  useEffect(() => {
    const { viewport } = loadSavedLayout();
    if (viewport) setViewport(viewport);
  }, [setViewport]);

  // ── Reflect highlighted/error state onto nodes ───────────────────────────
  const errorBlockIds = new Set(diagnostics.flatMap((d) => d.block_ids));
  const nodesWithState = nodes.map((n) => ({
    ...n,
    data: {
      ...n.data,
      highlighted: n.id === highlightedId,
      hasError: errorBlockIds.has(n.id),
      linked: linked.has(n.id),
    },
  }));

  // ── Expose selection tracking ─────────────────────────────────────────────
  function onSelectionChange({ nodes: selNodes }: { nodes: Node[] }) {
    selectedIdsRef.current = new Set(selNodes.map((n) => n.id));
    reportSelection();
  }

  /** Tell the workbench which single block is selected (same object → no re-render). */
  function reportSelection() {
    if (!activeRef.current) return;
    const ids = selectedIdsRef.current;
    const n = ids.size === 1 ? nodesRef.current.find((x) => ids.has(x.id)) : undefined;
    onSelect(n ? n.data.block : null);
  }

  // ── Window test API (active editor only) ─────────────────────────────────
  // Layout effect: registered in the same commit that shows the editor, so a
  // caller that sees the new project never reaches the previous editor.
  useLayoutEffect(() => {
    if (!active) return;
    const editorApi: AaronEditorAPI = {
      insertBlock,
      deleteBlock,
      selectBlock,
      deselectAll,
      connectPorts,
      deleteConnection,
      undoEditor,
      redoEditor,
      copySelected,
      pasteEditor,
      getDiagramState: () => ({
        blocks: nodesToBlocks(nodesRef.current),
        connections: edgesToConnections(edgesRef.current),
        selectedIds: Array.from(selectedIdsRef.current),
      }),
      getDiagnostics: () => diagnostics,
      searchBlocks,
      getConnectionError: () => connectionError,
      validateDiagramNow,
      setBlockType,
      setBlockParams,
    };

    (window as unknown as { aaronEditor: AaronEditorAPI }).aaronEditor = editorApi;

    // P0 compatibility helpers
    const win = window as Window &
      typeof globalThis & {
        aaronGetViewport?: () => Viewport;
        aaronRunBenchmark?: (count: number) => Promise<number[]>;
      };

    win.aaronGetViewport = () => getViewport();

    win.aaronRunBenchmark = async (count: number): Promise<number[]> => {
      const btn = document.querySelector(
        '[data-testid="interact-btn"]'
      ) as HTMLButtonElement | null;
      if (!btn) throw new Error("interact-btn element not found");
      const latencies: number[] = [];
      for (let i = 0; i < count; i++) {
        const t0 = performance.now();
        btn.click();
        await new Promise<void>((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
        );
        latencies.push(performance.now() - t0);
      }
      return latencies;
    };

    return () => {
      delete (window as unknown as { aaronEditor?: AaronEditorAPI }).aaronEditor;
      delete win.aaronGetViewport;
      delete win.aaronRunBenchmark;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, diagnostics, connectionError, getViewport]); // nodes/edges read from refs

  // ── Render ────────────────────────────────────────────────────────────────
  return (
    <SetBlockTypeContext.Provider value={setBlockType}>
      <div
        ref={wrapRef}
        style={{ width: "100%", height: "100%" }}
        onDragOver={(e) => {
          if (!e.dataTransfer.types.includes(BLOCK_DRAG_MIME)) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
        }}
        onDrop={(e) => {
          const kind = e.dataTransfer.getData(BLOCK_DRAG_MIME) as BlockKind;
          if (!(kind in BLOCK_SPECS)) return;
          e.preventDefault();
          const pos = screenToFlowPosition({ x: e.clientX, y: e.clientY });
          insertBlock(kind, pos.x - 60, pos.y - 30);
        }}
      >
      <ReactFlow
        nodes={nodesWithState}
        edges={edges}
        nodeTypes={nodeTypes}
        // Apply every change (incl. "dimensions": dropping it leaves nodes
        // unmeasured, so ReactFlow hides them on each update and clicks fall
        // through to the pane, clearing the selection).
        onNodesChange={(changes) => setNodes((nds) => applyNodeChanges(changes, nds))}
        onEdgesChange={(changes) => setEdges((eds) => applyEdgeChanges(changes, eds))}
        onConnect={onConnect}
        isValidConnection={isValidConnection}
        onMoveEnd={handleMoveEnd}
        onSelectionChange={onSelectionChange}
        deleteKeyCode={null}
        fitView
        style={{ width: "100%", height: "100%" }}
        aria-label="Block diagram canvas"
        id={active ? "diagram-canvas" : undefined}
      >
        <Background />
        <Controls aria-label="Diagram controls" />
        <MiniMap aria-label="Diagram minimap" />
      </ReactFlow>
      </div>

      {/* Connection error toast */}
      {connectionError && (
        <div
          role="alert"
          aria-live="assertive"
          data-testid="connection-error-toast"
          style={{
            position: "absolute",
            bottom: 16,
            left: "50%",
            transform: "translateX(-50%)",
            background: "#c92a2a",
            color: "#fff",
            padding: "6px 14px",
            borderRadius: 4,
            fontSize: 12,
            pointerEvents: "none",
            zIndex: 100,
          }}
        >
          {connectionError}
        </div>
      )}
    </SetBlockTypeContext.Provider>
  );
}
