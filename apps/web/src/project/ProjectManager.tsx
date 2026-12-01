/**
 * Project manager: the projects stored in this browser (open, rename,
 * duplicate, export, delete with undo), the New project form and Open from
 * disk, as one dialog with a tab per task.
 */

import { useState, type ReactElement } from "react";
import {
  ActionIcon, Badge, Button, Group, Menu, Modal, Radio, ScrollArea, Stack, Table, Tabs, Text, TextInput,
  UnstyledButton, VisuallyHidden,
} from "@mantine/core";
import { FILE_KINDS, cleanName, isCIdentifier, type NewProjectOptions, type Project, type ProjectFileKind, type ProjectTemplate } from "./project";
import type { StoredProject } from "./store";
import { useUndo } from "../docs/useUndo";

export type ManagerView = "projects" | "new" | "open";

export interface ProjectManagerProps {
  view: ManagerView | null;
  onView(v: ManagerView | null): void;
  current: string;
  stored: StoredProject[];
  onCreate(o: NewProjectOptions): Promise<string | null>;
  onOpenStored(name: string): void;
  /** Returns an error message, or null when renamed. */
  onRename(from: string, to: string): Promise<string | null>;
  onDuplicate(name: string): void;
  onDelete(name: string): void;
  onRestore(p: StoredProject): void;
  onExport(name: string): void;
  onPickFolder(): void;
  onPickFiles(): void;
}

const COUNT_NOUN: Record<ProjectFileKind, [string, string]> = {
  model: ["model", "models"],
  dictionary: ["dictionary", "dictionaries"],
  test: ["test suite", "test suites"],
  requirement: ["requirements file", "requirements files"],
};

function summary(p: Project): string {
  return FILE_KINDS.map((k) => {
    const n = p.proj.files.filter((f) => f.kind === k).length;
    return n ? `${n} ${COUNT_NOUN[k][n === 1 ? 0 : 1]}` : "";
  }).filter(Boolean).join(" · ") || "No files";
}

const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [["year", 31536e3], ["month", 2592e3], ["day", 86400], ["hour", 3600], ["minute", 60]];

function ago(t: number | undefined): string {
  if (!t) return "—";
  const s = (t - Date.now()) / 1000;
  for (const [unit, secs] of UNITS) if (Math.abs(s) >= secs) return rtf.format(Math.round(s / secs), unit);
  return "just now";
}

export function ProjectManager(props: ProjectManagerProps): ReactElement {
  const { view, onView } = props;
  return (
    <Modal opened={view !== null} onClose={() => onView(null)} title="Projects" size={780} data-testid="project-manager">
      <Tabs
        orientation="vertical"
        value={view}
        onChange={(v) => v && onView(v as ManagerView)}
        keepMounted={false}
        styles={{ panel: { paddingLeft: "var(--mantine-spacing-md)", minHeight: 360 } }}
      >
        <Tabs.List>
          <Tabs.Tab value="projects" data-testid="pm-tab-projects">Projects</Tabs.Tab>
          <Tabs.Tab value="new" data-testid="pm-tab-new">New project</Tabs.Tab>
          <Tabs.Tab value="open" data-testid="pm-tab-open">Open from disk</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="projects"><ProjectList {...props} /></Tabs.Panel>
        <Tabs.Panel value="new">
          <NewProjectForm
            stored={props.stored}
            onCreate={async (o) => {
              const err = await props.onCreate(o);
              if (!err) onView(null);
              return err;
            }}
            onCancel={() => onView(props.stored.length ? "projects" : null)}
          />
        </Tabs.Panel>
        <Tabs.Panel value="open">
          <Stack gap="sm">
            <Text size="sm">Open a project from your computer. It is copied into this browser's storage.</Text>
            <OpenChoice
              title="Project folder…"
              text="A folder that holds a .proj file and its models, dictionaries, tests and requirements."
              onClick={() => { onView(null); props.onPickFolder(); }}
              testId="pm-open-folder"
            />
            <OpenChoice
              title="Exported .zip or project files…"
              text="A .zip exported from Aaron, or a .proj file selected together with the files it lists."
              onClick={() => { onView(null); props.onPickFiles(); }}
              testId="pm-open-files"
            />
          </Stack>
        </Tabs.Panel>
      </Tabs>
    </Modal>
  );
}

function OpenChoice({ title, text, onClick, testId }: { title: string; text: string; onClick(): void; testId: string }): ReactElement {
  return (
    <UnstyledButton
      onClick={onClick}
      data-testid={testId}
      p="sm"
      style={{ border: "1px solid var(--mantine-color-gray-4)", borderRadius: "var(--mantine-radius-sm)" }}
    >
      <Text size="sm" fw={600}>{title}</Text>
      <Text size="xs" c="dimmed">{text}</Text>
    </UnstyledButton>
  );
}

// ── Stored projects ──────────────────────────────────────────────────────────

function ProjectList(props: ProjectManagerProps): ReactElement {
  const { stored, current } = props;
  const [filter, setFilter] = useState("");
  const [renaming, setRenaming] = useState<{ name: string; value: string; error: string | null } | null>(null);
  const [undoBar, offerUndo] = useUndo();
  const q = filter.trim().toLowerCase();
  const shown = stored.filter((r) => r.proj.name.toLowerCase().includes(q));

  const open = (name: string) => { props.onOpenStored(name); props.onView(null); };
  async function rename() {
    if (!renaming) return;
    const error = await props.onRename(renaming.name, renaming.value);
    setRenaming(error ? { ...renaming, error } : null);
  }

  if (!stored.length)
    return (
      <Stack align="flex-start" gap="xs" pt="md" data-testid="pm-empty">
        <Text size="sm" fw={600}>No projects in this browser yet</Text>
        <Text size="sm" c="dimmed">Create one, or open a project you exported earlier.</Text>
        <Group gap="xs">
          <Button size="xs" onClick={() => props.onView("new")}>New project</Button>
          <Button size="xs" variant="default" onClick={() => props.onView("open")}>Open from disk</Button>
        </Group>
      </Stack>
    );

  return (
    <Stack gap="xs">
      <Group justify="space-between" wrap="nowrap">
        <TextInput
          size="xs"
          placeholder="Filter by name"
          aria-label="Filter projects by name"
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
          style={{ flex: 1, maxWidth: 260 }}
          data-testid="pm-filter"
        />
        <Button size="xs" onClick={() => props.onView("new")}>New project</Button>
      </Group>
      {undoBar}
      <ScrollArea.Autosize mah={300}>
        <Table highlightOnHover verticalSpacing={6} data-testid="pm-table">
          <Table.Thead>
            <Table.Tr>
              <Table.Th>Name</Table.Th>
              <Table.Th>Contents</Table.Th>
              <Table.Th>Last saved</Table.Th>
              <Table.Th><VisuallyHidden>Actions</VisuallyHidden></Table.Th>
            </Table.Tr>
          </Table.Thead>
          <Table.Tbody>
            {shown.map((r) => {
              const name = r.proj.name;
              const isOpen = name === current;
              return (
                <Table.Tr key={name} data-testid={`pm-row-${name}`} onDoubleClick={() => !isOpen && open(name)}>
                  <Table.Td>
                    {renaming?.name === name ? (
                      <TextInput
                        size="xs"
                        autoFocus
                        value={renaming.value}
                        error={renaming.error}
                        aria-label={`New name for ${name}`}
                        onChange={(e) => setRenaming({ ...renaming, value: e.currentTarget.value, error: null })}
                        onBlur={() => setRenaming(null)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") void rename();
                          if (e.key === "Escape") { e.stopPropagation(); setRenaming(null); }
                        }}
                        data-testid="pm-rename-input"
                      />
                    ) : (
                      <Group gap={6} wrap="nowrap">
                        <Text size="sm" fw={600}>{name}</Text>
                        {isOpen && <Badge size="xs" variant="light">Current</Badge>}
                      </Group>
                    )}
                  </Table.Td>
                  <Table.Td><Text size="xs" c="dimmed">{summary(r)}</Text></Table.Td>
                  <Table.Td>
                    <Text size="xs" c="dimmed" title={r.savedAt ? new Date(r.savedAt).toLocaleString() : undefined}>
                      {ago(r.savedAt)}
                    </Text>
                  </Table.Td>
                  <Table.Td>
                    <Group gap={4} justify="flex-end" wrap="nowrap">
                      <Button size="compact-xs" variant="light" disabled={isOpen} onClick={() => open(name)} data-testid={`pm-open-${name}`}>
                        Open
                      </Button>
                      <Menu position="bottom-end" shadow="md">
                        <Menu.Target>
                          <ActionIcon variant="subtle" color="gray" aria-label={`More actions for ${name}`} data-testid={`pm-more-${name}`}>
                            ⋯
                          </ActionIcon>
                        </Menu.Target>
                        <Menu.Dropdown>
                          <Menu.Item onClick={() => setRenaming({ name, value: name, error: null })} data-testid={`pm-rename-${name}`}>Rename…</Menu.Item>
                          <Menu.Item onClick={() => props.onDuplicate(name)} data-testid={`pm-duplicate-${name}`}>Duplicate</Menu.Item>
                          <Menu.Item onClick={() => props.onExport(name)} data-testid={`pm-export-${name}`}>Export as .zip</Menu.Item>
                          <Menu.Divider />
                          <Menu.Item
                            color="red"
                            disabled={isOpen}
                            title={isOpen ? "Open another project before deleting this one" : undefined}
                            onClick={() => {
                              props.onDelete(name);
                              offerUndo({ label: `Deleted ${name}`, restore: () => props.onRestore(r) });
                            }}
                            data-testid={`pm-delete-${name}`}
                          >
                            Delete
                          </Menu.Item>
                        </Menu.Dropdown>
                      </Menu>
                    </Group>
                  </Table.Td>
                </Table.Tr>
              );
            })}
            {!shown.length && (
              <Table.Tr>
                <Table.Td colSpan={4}><Text size="sm" c="dimmed">No project matches “{filter.trim()}”.</Text></Table.Td>
              </Table.Tr>
            )}
          </Table.Tbody>
        </Table>
      </ScrollArea.Autosize>
      <Text size="xs" c="dimmed">
        Projects are kept in this browser's storage. Export a .zip to back one up or move it to another computer.
      </Text>
    </Stack>
  );
}

// ── New project ─────────────────────────────────────────────────────────────

const TEMPLATES: { value: ProjectTemplate; label: string; text: string }[] = [
  { value: "model", label: "Model only", text: "One empty model, ready to draw. Add dictionaries, tests and requirements later from Add to Project." },
  { value: "workflow", label: "Model with dictionary, tests and requirements", text: "Also creates Data.dd, Tests.test and Requirements.req, so calibration, testing and traceability are ready to use." },
];

function NewProjectForm({ stored, onCreate, onCancel }: {
  stored: StoredProject[];
  onCreate(o: NewProjectOptions): Promise<string | null>;
  onCancel(): void;
}): ReactElement {
  const [name, setName] = useState("");
  const [functionName, setFunctionName] = useState("MyFunction");
  const [template, setTemplate] = useState<ProjectTemplate>("model");
  const [errors, setErrors] = useState<{ name?: string; fn?: string }>({});
  const clean = cleanName(name);
  const nameError = errors.name ??
    (clean && stored.some((r) => r.proj.name === clean) ? `A project named ${clean} is already stored in this browser` : undefined);

  async function submit() {
    if (!isCIdentifier(functionName)) {
      setErrors({ fn: "Use letters, digits and _, and don't start with a digit" });
      return;
    }
    const err = await onCreate({ name, functionName, template });
    if (err) setErrors({ name: err });
  }

  return (
    <form onSubmit={(e) => { e.preventDefault(); void submit(); }}>
      <Stack gap="md">
        <TextInput
          data-autofocus
          label="Project name"
          placeholder="e.g. Engine_Ctl"
          description={clean && clean !== name.trim() ? `Saved as ${clean}.proj` : "Letters, digits, - and _"}
          value={name}
          error={nameError}
          onChange={(e) => { setName(e.currentTarget.value); setErrors({}); }}
          data-testid="name-modal-input"
        />
        <TextInput
          label="C function name"
          description="Generate C names the function and its .c and .h files after this. You can change it later."
          value={functionName}
          error={errors.fn}
          onChange={(e) => { setFunctionName(e.currentTarget.value); setErrors({}); }}
          styles={{ input: { fontFamily: "var(--mantine-font-family-monospace)" } }}
          data-testid="pm-function-name"
        />
        <Radio.Group label="Start with" value={template} onChange={(v) => setTemplate(v as ProjectTemplate)}>
          <Stack gap="xs" mt={6}>
            {TEMPLATES.map((t) => (
              <Radio.Card key={t.value} value={t.value} p="sm" radius="sm" data-testid={`pm-template-${t.value}`}>
                <Group wrap="nowrap" align="flex-start" gap="sm">
                  <Radio.Indicator mt={2} />
                  <div>
                    <Text size="sm" fw={600}>{t.label}</Text>
                    <Text size="xs" c="dimmed">{t.text}</Text>
                  </div>
                </Group>
              </Radio.Card>
            ))}
          </Stack>
        </Radio.Group>
        <Group justify="flex-end">
          <Button variant="default" onClick={onCancel}>Cancel</Button>
          <Button type="submit" data-testid="name-modal-ok">Create project</Button>
        </Group>
      </Stack>
    </form>
  );
}
