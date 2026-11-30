/**
 * Tabbed ribbon (Simulink-style): Modeling (block library dropdowns per
 * category + search), C Code (compiler options and generation), View (docks)
 * and a contextual Block tab shown while one block is selected.
 */

import React, { useState, type ReactElement, type ReactNode } from "react";
import { Button, Group, Menu, Stack, Tabs, Text, TextInput, Tooltip } from "@mantine/core";
import type { BlockKind } from "../schema/types";
import { BLOCK_SPECS, CATEGORIES, P1_PALETTE_ORDER } from "../editor/blockDefs";

/** MIME type carried by a library item dragged onto the canvas. */
export const BLOCK_DRAG_MIME = "application/x-aaron-block";

export type DockKey = "left" | "right" | "bottom";

export interface RibbonProps {
  tab: string;
  onTab(tab: string): void;
  /** Blocks can only be inserted while a model is the active document. */
  modelOpen: boolean;
  onInsert(kind: BlockKind): void;
  /** C Code tab content (compiler options, generate, preview, download). */
  code: ReactNode;
  docks: Record<DockKey, boolean>;
  onToggleDock(k: DockKey): void;
  onResetLayout(): void;
  /** Contextual Block tab content; null hides the tab. */
  block: ReactNode | null;
}

const DOCK_LABEL: Record<DockKey, string> = { left: "Project explorer", right: "Properties", bottom: "Simulation & tests" };

export function Ribbon(p: RibbonProps): ReactElement {
  return (
    <Tabs
      value={p.tab}
      onChange={(t) => t && p.onTab(t)}
      variant="outline"
      style={{ flex: 1, display: "flex", flexDirection: "column", minHeight: 0 }}
      data-testid="block-ribbon"
      role="toolbar"
      aria-label="Block library"
    >
      <Tabs.List style={{ paddingLeft: 6 }}>
        <Tabs.Tab value="modeling" data-testid="ribbon-tab-modeling">Modeling</Tabs.Tab>
        <Tabs.Tab value="code" data-testid="ribbon-tab-code">C Code</Tabs.Tab>
        <Tabs.Tab value="view" data-testid="ribbon-tab-view">View</Tabs.Tab>
        {p.block && (
          <Tabs.Tab value="block" data-testid="ribbon-tab-block" color="orange" style={{ fontWeight: 700 }}>
            Block
          </Tabs.Tab>
        )}
      </Tabs.List>

      <Tabs.Panel value="modeling" style={PANEL}>
        <LibraryBar enabled={p.modelOpen} onInsert={p.onInsert} />
      </Tabs.Panel>
      <Tabs.Panel value="code" style={PANEL}>
        <Group gap="xs" wrap="nowrap" align="center" data-testid="ribbon-code">{p.code}</Group>
      </Tabs.Panel>
      <Tabs.Panel value="view" style={PANEL}>
        <Group gap="xs" wrap="nowrap" data-testid="ribbon-view">
          <Text size="xs" fw={700}>Panels</Text>
          {(Object.keys(DOCK_LABEL) as DockKey[]).map((k) => (
            <Button
              key={k}
              size="compact-xs"
              variant={p.docks[k] ? "filled" : "default"}
              onClick={() => p.onToggleDock(k)}
              aria-pressed={p.docks[k]}
              data-testid={`view-toggle-${k}`}
            >
              {DOCK_LABEL[k]}
            </Button>
          ))}
          <Button size="compact-xs" variant="subtle" onClick={p.onResetLayout} data-testid="view-reset-layout">
            Reset layout
          </Button>
          <Text size="xs" c="dimmed">Ctrl+Alt+1/2/3 toggle panels · Alt+1–4 focus panels</Text>
        </Group>
      </Tabs.Panel>
      {p.block && (
        <Tabs.Panel value="block" style={PANEL}>
          {p.block}
        </Tabs.Panel>
      )}
    </Tabs>
  );
}

const PANEL: React.CSSProperties = { padding: "4px 8px", overflowX: "auto", overflowY: "hidden" };

// ─── Block library: one dropdown per category + search ─────────────────────

function LibraryBar({ enabled, onInsert }: { enabled: boolean; onInsert(kind: BlockKind): void }): ReactElement {
  const [search, setSearch] = useState("");
  const [focus, setFocus] = useState(0);
  const [openCat, setOpenCat] = useState<string | null>(null);
  const q = search.trim().toLowerCase();
  const results = q
    ? P1_PALETTE_ORDER.filter((k) => BLOCK_SPECS[k].label.toLowerCase().includes(q) || k.includes(q))
    : [];
  const insert = (k: BlockKind) => { if (enabled) onInsert(k); };

  return (
    <Group gap={6} wrap="nowrap" align="center">
      <div style={{ position: "relative" }}>
        <TextInput
          size="xs"
          placeholder="Search blocks…"
          value={search}
          onChange={(e) => { setSearch(e.currentTarget.value); setFocus(0); }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") { e.preventDefault(); setFocus((i) => Math.min(i + 1, results.length - 1)); }
            else if (e.key === "ArrowUp") { e.preventDefault(); setFocus((i) => Math.max(i - 1, 0)); }
            else if (e.key === "Enter" && results[focus]) { e.preventDefault(); insert(results[focus]); setSearch(""); }
            else if (e.key === "Escape") setSearch("");
          }}
          data-testid="block-search-input"
          aria-label="Search blocks"
          id="palette-search"
          style={{ width: 150 }}
        />
        {results.length > 0 && (
          <div role="listbox" aria-label="Search results" data-testid="block-search-results" style={RESULTS}>
            {results.map((k, i) => (
              <button
                key={k}
                role="option"
                aria-selected={i === focus}
                disabled={!enabled}
                data-testid={`search-result-${k}`}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => { insert(k); setSearch(""); }}
                style={{ ...ITEM, background: i === focus ? "#e7f5ff" : "transparent" }}
              >
                <b>{BLOCK_SPECS[k].label}</b> <span style={{ color: "#868e96" }}>{BLOCK_SPECS[k].category}</span>
              </button>
            ))}
          </div>
        )}
      </div>
      <Group gap={4} wrap="nowrap" role="group" aria-label="Block palette" data-testid="block-palette">
        {CATEGORIES.map((cat) => {
          const kinds = P1_PALETTE_ORDER.filter((k) => BLOCK_SPECS[k].category === cat);
          return (
            <Menu
              key={cat}
              opened={openCat === cat}
              onChange={(o) => setOpenCat(o ? cat : null)}
              keepMounted
              withinPortal={false}
              position="bottom-start"
              shadow="md"
            >
              <Menu.Target>
                <Button size="compact-sm" variant="light" rightSection="▾" data-testid={`ribbon-cat-${cat}`} aria-label={`${cat} blocks`}>
                  {cat}
                </Button>
              </Menu.Target>
              <Menu.Dropdown style={{ maxHeight: 420, overflowY: "auto" }}>
                <Menu.Label>{cat} — click to insert, or drag onto the canvas</Menu.Label>
                {kinds.map((k) => {
                  const spec = BLOCK_SPECS[k];
                  return (
                    <Tooltip key={k} label={spec.description} position="right" openDelay={400} withinPortal>
                      <Menu.Item
                        data-testid={`palette-btn-${k}`}
                        data-palette-kind={k}
                        data-palette-category={cat}
                        aria-label={`Insert ${spec.label} block. ${spec.description}. ${spec.typeCue}`}
                        disabled={!enabled}
                        draggable={enabled}
                        onDragStart={(e: React.DragEvent) => {
                          e.dataTransfer.setData(BLOCK_DRAG_MIME, k);
                          e.dataTransfer.effectAllowed = "copy";
                        }}
                        onDragEnd={() => setOpenCat(null)}
                        onClick={() => insert(k)}
                        rightSection={<Text size="xs" c="dimmed" fs="italic">{spec.typeCue}</Text>}
                      >
                        <Stack gap={0}>
                          <Text size="xs" fw={600}>{spec.label}</Text>
                        </Stack>
                      </Menu.Item>
                    </Tooltip>
                  );
                })}
              </Menu.Dropdown>
            </Menu>
          );
        })}
      </Group>
      {!enabled && <Text size="xs" c="dimmed">Open a model to insert blocks</Text>}
    </Group>
  );
}

const RESULTS: React.CSSProperties = {
  position: "absolute", top: "100%", left: 0, zIndex: 400, background: "#fff", border: "1px solid #dee2e6",
  borderRadius: 4, boxShadow: "0 4px 12px rgba(0,0,0,.15)", minWidth: 220, maxHeight: 300, overflowY: "auto",
};
const ITEM: React.CSSProperties = {
  display: "block", width: "100%", textAlign: "left", border: "none", padding: "4px 8px", fontSize: 12, cursor: "pointer",
};
