/**
 * Project structure: a `.proj` file listing the project's files (by relative
 * path) and its compiler options, plus the files themselves.
 *
 *   MyProject.proj
 *   models/Model.model              { model: Model, layout: {blockId: {x, y}} }
 *   dictionaries/Signals.dd         { entries: DictionaryEntry[] }
 *   tests/Smoke.test                CLI test-suite JSON (same as `aaron test`)
 *   requirements/Reqs.req           { requirements: [{id, title, text, links}] }
 */

import { SCALAR_TYPES, type Model } from "../schema/types";

export type ProjectFileKind = "model" | "dictionary" | "test" | "requirement";

export const FILE_KINDS: readonly ProjectFileKind[] = ["model", "dictionary", "test", "requirement"];

export const KIND_INFO: Record<ProjectFileKind, { ext: string; dir: string; label: string; noun: string }> = {
  model: { ext: ".model", dir: "models", label: "Models", noun: "Model" },
  dictionary: { ext: ".dd", dir: "dictionaries", label: "Data Dictionaries", noun: "Data Dictionary" },
  test: { ext: ".test", dir: "tests", label: "Tests", noun: "Test" },
  requirement: { ext: ".req", dir: "requirements", label: "Requirements", noun: "Requirements" },
};

export const PROJ_FORMAT = "aaron-proj/1";

export interface CompilerOptions {
  /** Path of the model that Generate C builds. */
  entry_model: string | null;
  /** Name of the generated C function (and of the .c/.h files). */
  function_name: string;
}

export interface ProjFile {
  format: typeof PROJ_FORMAT;
  name: string;
  compiler: CompilerOptions;
  files: { path: string; kind: ProjectFileKind }[];
}

/** An open project: the `.proj` document plus every listed file's text. */
export interface Project {
  proj: ProjFile;
  contents: Record<string, string>;
}

/** Contents of a `.model` file. */
export interface ModelFile {
  model: Model;
  layout: Record<string, { x: number; y: number }>;
}

// ── Helpers ─────────────────────────────────────────────────────────────────

const json = (v: unknown): string => JSON.stringify(v, null, 2) + "\n";

/** File name stem allowed for projects and project files. */
export function cleanName(name: string): string {
  return name.trim().replace(/[^A-Za-z0-9_-]+/g, "_").replace(/^_+|_+$/g, "");
}

export function kindOfPath(path: string): ProjectFileKind | null {
  return FILE_KINDS.find((k) => path.toLowerCase().endsWith(KIND_INFO[k].ext)) ?? null;
}

export function baseName(path: string): string {
  const file = path.split("/").pop() ?? path;
  const kind = kindOfPath(file);
  return kind ? file.slice(0, -KIND_INFO[kind].ext.length) : file;
}

export function projFileName(p: Project): string {
  return `${p.proj.name}.proj`;
}

export function parseModelFile(text: string): ModelFile {
  const m = JSON.parse(text) as ModelFile;
  return { model: m.model, layout: m.layout ?? {} };
}

function defaultContent(kind: ProjectFileKind, name: string): string {
  switch (kind) {
    case "model":
      return json({
        model: { id: `m-${name}-${Date.now().toString(36)}`, name, blocks: [], connections: [] },
        layout: {},
      });
    case "dictionary":
      return json({ entries: [] });
    case "test":
      return json({ id: `suite-${name}`, description: "", oracle_revision: "1", initial_calibration: {}, cases: [] });
    case "requirement":
      return json({ requirements: [{ id: "REQ-001", title: "", text: "", links: [] }] });
  }
}

// ── Validation ──────────────────────────────────────────────────────────────

const isObj = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

/** Error message if `text` is not a valid file of `kind`, else null. */
export function validateContent(kind: ProjectFileKind, text: string): string | null {
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch (e) {
    return `invalid JSON: ${(e as Error).message}`;
  }
  if (!isObj(v)) return "expected a JSON object";
  switch (kind) {
    case "model": {
      const m = v.model;
      if (!isObj(m) || typeof m.id !== "string" || typeof m.name !== "string" ||
          !Array.isArray(m.blocks) || !Array.isArray(m.connections))
        return "expected { model: { id, name, blocks: [], connections: [] }, layout }";
      if (v.layout !== undefined && !isObj(v.layout)) return "layout must be an object";
      return null;
    }
    case "dictionary": {
      if (!Array.isArray(v.entries)) return "expected { entries: [] }";
      for (const e of v.entries) {
        if (!isObj(e) || typeof e.id !== "string" || typeof e.name !== "string")
          return "each entry needs an id and a name";
        if (!(SCALAR_TYPES as readonly unknown[]).includes(e.signal_type))
          return `entry '${e.name}': signal_type must be one of ${SCALAR_TYPES.join("|")}`;
      }
      return null;
    }
    case "test":
      return typeof v.id === "string" && Array.isArray(v.cases) ? null : "expected { id, cases: [] }";
    case "requirement": {
      if (!Array.isArray(v.requirements)) return "expected { requirements: [] }";
      const ids = new Set<string>();
      for (const r of v.requirements) {
        if (!isObj(r) || typeof r.id !== "string" || typeof r.text !== "string")
          return "each requirement needs an id and a text";
        if (ids.has(r.id)) return `duplicate requirement id '${r.id}'`;
        ids.add(r.id);
      }
      return null;
    }
  }
}

// ── Mutations (all return a new Project; throw Error with a user message) ────

/** "model": one empty model; "workflow": also a dictionary, a test suite and requirements. */
export type ProjectTemplate = "model" | "workflow";

export interface NewProjectOptions {
  name: string;
  functionName?: string;
  template?: ProjectTemplate;
}

/** A valid C identifier for the generated function. */
export const isCIdentifier = (s: string): boolean => /^[A-Za-z_][A-Za-z0-9_]*$/.test(s);

export function newProject(name: string, opts: Omit<NewProjectOptions, "name"> = {}): Project {
  const clean = cleanName(name);
  if (!clean) throw new Error("Project name is empty");
  const fn = opts.functionName ?? "MyFunction";
  if (!isCIdentifier(fn)) throw new Error(`'${fn}' is not a valid C function name`);
  const model = `${KIND_INFO.model.dir}/Model${KIND_INFO.model.ext}`;
  let p: Project = {
    proj: {
      format: PROJ_FORMAT,
      name: clean,
      compiler: { entry_model: model, function_name: fn },
      files: [{ path: model, kind: "model" }],
    },
    contents: { [model]: defaultContent("model", "Model") },
  };
  if (opts.template === "workflow") {
    p = addNewFile(p, "dictionary", "Data").project;
    p = addNewFile(p, "test", "Tests").project;
    p = addNewFile(p, "requirement", "Requirements").project;
  }
  return p;
}

/** One model with nothing drawn in it, e.g. a fresh Untitled: not worth storing. */
export function isBlank(p: Project): boolean {
  const [only, ...rest] = p.proj.files;
  return !rest.length && only?.kind === "model" && parseModelFile(p.contents[only.path]).model.blocks.length === 0;
}

/** Add `text` at `path`; the kind comes from the extension. */
export function addFile(p: Project, path: string, text: string): Project {
  const kind = kindOfPath(path);
  if (!kind) throw new Error(`${path}: unsupported file type`);
  if (p.proj.files.some((f) => f.path === path)) throw new Error(`${path} is already in the project`);
  const err = validateContent(kind, text);
  if (err) throw new Error(`${path}: ${err}`);
  const proj = { ...p.proj, files: [...p.proj.files, { path, kind }] };
  if (kind === "model" && !proj.compiler.entry_model) proj.compiler = { ...proj.compiler, entry_model: path };
  return { proj, contents: { ...p.contents, [path]: text } };
}

/** Create an empty file of `kind` named `name` in that kind's folder. */
export function addNewFile(p: Project, kind: ProjectFileKind, name: string): { project: Project; path: string } {
  const clean = cleanName(name);
  if (!clean) throw new Error("File name is empty");
  const path = `${KIND_INFO[kind].dir}/${clean}${KIND_INFO[kind].ext}`;
  return { project: addFile(p, path, defaultContent(kind, clean)), path };
}

export function removeFile(p: Project, path: string): Project {
  const contents = { ...p.contents };
  delete contents[path];
  const files = p.proj.files.filter((f) => f.path !== path);
  const compiler = p.proj.compiler.entry_model === path
    ? { ...p.proj.compiler, entry_model: files.find((f) => f.kind === "model")?.path ?? null }
    : p.proj.compiler;
  return { proj: { ...p.proj, files, compiler }, contents };
}

export function updateFile(p: Project, path: string, text: string): Project {
  return { ...p, contents: { ...p.contents, [path]: text } };
}

export function setCompiler(p: Project, patch: Partial<CompilerOptions>): Project {
  return { ...p, proj: { ...p.proj, compiler: { ...p.proj.compiler, ...patch } } };
}

// ── Import / export ────────────────────────────────────────────────────────

/** Every file of the project keyed by its path, the `.proj` at the root. */
export function exportFiles(p: Project): Record<string, string> {
  return { [projFileName(p)]: json(p.proj), ...p.contents };
}

function safeRelPath(path: string): boolean {
  return path.length > 0 && !path.startsWith("/") && !path.includes("\\") &&
    !/^[A-Za-z]:/.test(path) && path.split("/").every((s) => s !== "" && s !== "." && s !== "..");
}

/**
 * Build a project from a set of files (a picked folder, picked files or an
 * unzipped archive). Exactly one `.proj` is required; its file paths are
 * resolved relative to the `.proj`'s folder. Throws on any problem, so the
 * caller keeps the currently open project.
 */
export function importFiles(files: Record<string, string>): Project {
  const projPaths = Object.keys(files).filter((f) => f.toLowerCase().endsWith(".proj"));
  if (projPaths.length !== 1)
    throw new Error(projPaths.length ? `More than one .proj file: ${projPaths.join(", ")}` : "No .proj file selected");
  const projPath = projPaths[0];
  const dir = projPath.includes("/") ? projPath.slice(0, projPath.lastIndexOf("/") + 1) : "";

  let proj: ProjFile;
  try {
    proj = JSON.parse(files[projPath]) as ProjFile;
  } catch (e) {
    throw new Error(`${projPath}: invalid JSON: ${(e as Error).message}`);
  }
  if (proj.format !== PROJ_FORMAT) throw new Error(`${projPath}: unsupported format '${proj.format}' (expected ${PROJ_FORMAT})`);
  if (!Array.isArray(proj.files) || !isObj(proj.compiler)) throw new Error(`${projPath}: missing files or compiler options`);
  const name = cleanName(String(proj.name ?? "")) || cleanName(baseName(projPath).replace(/\.proj$/i, ""));

  let project: Project = {
    proj: {
      format: PROJ_FORMAT,
      name,
      compiler: { entry_model: null, function_name: String(proj.compiler.function_name ?? "MyFunction") },
      files: [],
    },
    contents: {},
  };
  for (const f of proj.files) {
    if (!isObj(f) || typeof f.path !== "string" || !safeRelPath(f.path)) throw new Error(`${projPath}: unsafe file path ${JSON.stringify(f?.path)}`);
    if (kindOfPath(f.path) !== f.kind) throw new Error(`${f.path}: kind '${f.kind}' does not match its extension`);
    const text = files[dir + f.path];
    if (text === undefined) throw new Error(`${f.path} is listed in ${projPath} but was not selected`);
    project = addFile(project, f.path, text);
  }
  // Keep the declared entry model if it exists; otherwise addFile chose the first model.
  const entry = proj.compiler.entry_model;
  if (typeof entry === "string" && kindOfPath(entry) === "model" && project.contents[entry] !== undefined)
    project = setCompiler(project, { entry_model: entry });
  return project;
}
