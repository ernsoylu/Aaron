/**
 * Project UI: File / Add to Project menus, Project Explorer, compiler
 * options, a JSON editor for non-model files and the name prompt.
 */

import React, { useRef, useState, type ReactElement } from "react";
import { Button, Group, Menu, Modal, NativeSelect, Stack, Text, TextInput, Textarea } from "@mantine/core";
import {
  FILE_KINDS,
  KIND_INFO,
  baseName,
  validateContent,
  type Project,
  type ProjectFileKind,
} from "./project";
import { ProjectManager, type ManagerView, type ProjectManagerProps } from "./ProjectManager";

// ── Menus ───────────────────────────────────────────────────────────────────

interface ProjectMenusProps extends Omit<ProjectManagerProps, "view" | "onView" | "current" | "onPickFolder" | "onPickFiles"> {
  project: Project;
  onOpen(files: FileList): void;
  onSave(): void;
  onNewFile(kind: ProjectFileKind): void;
  onAddExisting(files: FileList): void;
}

/** Hidden <input type=file>; `pick()` opens it and hands over the FileList. */
function useFilePicker(onPick: (files: FileList) => void, attrs: Record<string, unknown>, testId: string) {
  const ref = useRef<HTMLInputElement>(null);
  const input = (
    <input
      ref={ref}
      type="file"
      hidden
      data-testid={testId}
      {...attrs}
      onChange={(e) => {
        if (e.currentTarget.files?.length) onPick(e.currentTarget.files);
        e.currentTarget.value = "";
      }}
    />
  );
  return { input, pick: () => ref.current?.click() };
}

const PROJECT_EXTS = [".proj", ...FILE_KINDS.map((k) => KIND_INFO[k].ext)].join(",");
const FILE_EXTS = FILE_KINDS.map((k) => KIND_INFO[k].ext).join(",");

export function ProjectMenus(props: ProjectMenusProps): ReactElement {
  const folder = useFilePicker(props.onOpen, { webkitdirectory: "", directory: "" }, "open-project-folder-input");
  const files = useFilePicker(props.onOpen, { multiple: true, accept: `${PROJECT_EXTS},.zip` }, "open-project-files-input");
  const existing = useFilePicker(props.onAddExisting, { multiple: true, accept: FILE_EXTS }, "add-existing-input");
  const btn = { size: "compact-sm", variant: "subtle", color: "dark" } as const;
  const [view, setView] = useState<ManagerView | null>(null);
  const recent = props.stored.map((r) => r.proj.name).filter((n) => n !== props.project.proj.name).slice(0, 5);
  return (
    <Group gap={2} component="nav" aria-label="Main menu">
      {folder.input}
      {files.input}
      {existing.input}
      <ProjectManager
        {...props}
        view={view}
        onView={setView}
        current={props.project.proj.name}
        onPickFolder={folder.pick}
        onPickFiles={files.pick}
      />
      <Menu position="bottom-start" shadow="md">
        <Menu.Target>
          <Button {...btn} data-testid="menu-file">File</Button>
        </Menu.Target>
        <Menu.Dropdown>
          <Menu.Item onClick={() => setView("new")} data-testid="menu-new-project">New Project…</Menu.Item>
          <Menu.Item onClick={() => setView("open")} data-testid="menu-open-project">Open…</Menu.Item>
          <Menu.Item onClick={() => setView("projects")} data-testid="menu-manage-projects">Manage Projects…</Menu.Item>
          <Menu.Divider />
          <Menu.Item onClick={props.onSave} data-testid="menu-save">Save</Menu.Item>
          <Menu.Item onClick={() => props.onExport(props.project.proj.name)} data-testid="menu-export">Export Project (.zip)</Menu.Item>
          {recent.length > 0 && <Menu.Divider />}
          {recent.length > 0 && <Menu.Label>Recent</Menu.Label>}
          {recent.map((name) => (
            <Menu.Item key={name} onClick={() => props.onOpenStored(name)} data-testid={`menu-recent-${name}`}>
              {name}
            </Menu.Item>
          ))}
        </Menu.Dropdown>
      </Menu>
      <Menu position="bottom-start" shadow="md">
        <Menu.Target>
          <Button {...btn} data-testid="menu-add">Add to Project</Button>
        </Menu.Target>
        <Menu.Dropdown>
          {FILE_KINDS.map((k) => (
            <Menu.Item key={k} onClick={() => props.onNewFile(k)} data-testid={`menu-new-${k}`}>
              New {KIND_INFO[k].noun}…
            </Menu.Item>
          ))}
          <Menu.Divider />
          <Menu.Item onClick={existing.pick} data-testid="menu-add-existing">Add Existing Files…</Menu.Item>
        </Menu.Dropdown>
      </Menu>
    </Group>
  );
}

// ── Project Explorer ─────────────────────────────────────────────────────────

interface ProjectExplorerProps {
  project: Project;
  activePath: string | null;
  status: { ok: boolean; text: string } | null;
  onOpenFile(path: string): void;
  onRemoveFile(path: string): void;
  /** Undo line for the last removed file. */
  undoBar?: ReactElement | null;
}

export function ProjectExplorer({ project, activePath, status, onOpenFile, onRemoveFile, undoBar }: ProjectExplorerProps): ReactElement {
  const entry = project.proj.compiler.entry_model;
  return (
    <Stack p="xs" gap={6} data-testid="left-panel" role="region" aria-label="Project explorer">
      <Text fw={700} size="sm" id="left-panel-first-focusable" tabIndex={-1} data-testid="project-name">
        {project.proj.name}.proj
      </Text>
      {status && (
        <Text size="xs" c={status.ok ? "green" : "red"} role="status" data-testid="project-status">
          {status.text}
        </Text>
      )}
      {undoBar}
      {FILE_KINDS.map((kind) => {
        const files = project.proj.files.filter((f) => f.kind === kind);
        return (
          <div key={kind} role="group" aria-label={KIND_INFO[kind].label} data-testid={`explorer-group-${kind}`}>
            <Text size="xs" fw={600} c="dimmed">
              {KIND_INFO[kind].label} ({files.length})
            </Text>
            {files.map((f) => (
              <Group key={f.path} gap={0} wrap="nowrap">
                <Button
                  size="compact-xs"
                  variant={f.path === activePath ? "light" : "subtle"}
                  color="dark"
                  justify="flex-start"
                  style={{ flex: 1, fontWeight: f.path === activePath ? 700 : 400 }}
                  onClick={() => onOpenFile(f.path)}
                  title={f.path}
                  aria-current={f.path === activePath ? "true" : undefined}
                  data-testid={`explorer-file-${f.path}`}
                >
                  {baseName(f.path)}
                  {KIND_INFO[kind].ext}
                  {f.path === entry ? " ★" : ""}
                </Button>
                <Button
                  size="compact-xs"
                  variant="subtle"
                  color="gray"
                  onClick={() => onRemoveFile(f.path)}
                  aria-label={`Remove ${f.path} from project`}
                  data-testid={`explorer-remove-${f.path}`}
                >
                  ×
                </Button>
              </Group>
            ))}
          </div>
        );
      })}
    </Stack>
  );
}

// ── Compiler options ─────────────────────────────────────────────────────────

interface CompilerOptionsProps {
  project: Project;
  onChange(patch: { entry_model?: string | null; function_name?: string }): void;
}

export function CompilerOptionsForm({ project, onChange }: CompilerOptionsProps): ReactElement {
  const { compiler, files } = project.proj;
  const models = files.filter((f) => f.kind === "model");
  return (
    <Group gap="xs" wrap="nowrap" align="flex-end" role="group" aria-label="Compiler options">
      <NativeSelect
        size="xs"
        label="Entry model"
        value={compiler.entry_model ?? ""}
        data={models.length ? models.map((m) => ({ value: m.path, label: baseName(m.path) })) : [{ value: "", label: "(no models)" }]}
        onChange={(e) => onChange({ entry_model: e.currentTarget.value || null })}
        data-testid="entry-model-select"
      />
      <TextInput
        size="xs"
        label="Function name"
        value={compiler.function_name}
        onChange={(e) => onChange({ function_name: e.currentTarget.value })}
        data-testid="function-name-input"
        style={{ width: 140 }}
      />
    </Group>
  );
}

// ── JSON editor for dictionary / test / requirement files ────────────────────

interface FileTextEditorProps {
  path: string;
  kind: ProjectFileKind;
  text: string;
  onApply(text: string): void;
}

export function FileTextEditor({ path, kind, text, onApply }: FileTextEditorProps): ReactElement {
  const [draft, setDraft] = useState(text);
  const [error, setError] = useState<string | null>(null);
  const dirty = draft !== text;
  return (
    <Stack p="xs" gap="xs" style={{ height: "100%" }} data-testid="file-editor">
      <Group justify="space-between">
        <Text size="sm" fw={700}>{path}</Text>
        <Group gap="xs">
          {error && <Text size="xs" c="red" role="alert" data-testid="file-editor-error">{error}</Text>}
          {!error && <Text size="xs" c="dimmed" data-testid="file-editor-status">{dirty ? "Unsaved changes" : "Saved"}</Text>}
          <Button
            size="xs"
            disabled={!dirty}
            data-testid="file-editor-apply"
            onClick={() => {
              const err = validateContent(kind, draft);
              setError(err);
              if (!err) onApply(draft);
            }}
          >
            Apply
          </Button>
        </Group>
      </Group>
      <Textarea
        value={draft}
        onChange={(e) => { setDraft(e.currentTarget.value); setError(null); }}
        styles={{ input: { fontFamily: "monospace", fontSize: 12, height: "100%" }, wrapper: { height: "100%" }, root: { flex: 1 } }}
        aria-label={`${KIND_INFO[kind].noun} file ${path}`}
        data-testid="file-editor-text"
        spellCheck={false}
      />
    </Stack>
  );
}

// ── Open: name already stored ────────────────────────────────────────────────

export interface OpenConflict {
  name: string;
  /** Free name to open it under instead, e.g. Name_2. */
  copyName: string;
  resolve(choice: "replace" | "copy" | null): void;
}

export function OpenConflictModal({ conflict }: { conflict: OpenConflict | null }): ReactElement {
  return (
    <Modal opened={conflict !== null} onClose={() => conflict?.resolve(null)} title="Project already stored" size="md">
      <Stack gap="md">
        <Text size="sm">
          This browser already stores a project named <b>{conflict?.name}</b>. Replace it with the one you are
          opening, or keep both by opening it as <b>{conflict?.copyName}</b>.
        </Text>
        <Group justify="flex-end" gap="xs">
          <Button variant="default" onClick={() => conflict?.resolve(null)}>Cancel</Button>
          <Button variant="default" onClick={() => conflict?.resolve("copy")} data-testid="open-conflict-copy">
            Keep both
          </Button>
          <Button color="red" onClick={() => conflict?.resolve("replace")} data-testid="open-conflict-replace">
            Replace stored project
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}

// ── Name prompt ──────────────────────────────────────────────────────────────

export interface NamePrompt {
  title: string;
  initial: string;
  /** Returns an error message, or null when accepted. */
  submit(name: string): Promise<string | null>;
}

export function NameModal({ prompt, onClose }: { prompt: NamePrompt | null; onClose(): void }): ReactElement {
  const [value, setValue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [lastPrompt, setLastPrompt] = useState<NamePrompt | null>(null);
  if (prompt !== lastPrompt) {
    setLastPrompt(prompt);
    setValue(prompt?.initial ?? "");
    setError(null);
  }
  async function submit() {
    if (!prompt) return;
    const err = await prompt.submit(value);
    if (err) setError(err);
    else onClose();
  }
  return (
    <Modal opened={prompt !== null} onClose={onClose} title={prompt?.title} size="sm">
      <form onSubmit={(e) => { e.preventDefault(); void submit(); }}>
        <Stack gap="xs">
          <TextInput
            data-autofocus
            label="Name"
            value={value}
            error={error}
            onChange={(e) => { setValue(e.currentTarget.value); setError(null); }}
            data-testid="name-modal-input"
          />
          <Group justify="flex-end">
            <Button variant="default" onClick={onClose}>Cancel</Button>
            <Button type="submit" data-testid="name-modal-ok">Create</Button>
          </Group>
        </Stack>
      </form>
    </Modal>
  );
}
