/**
 * Frame for a structured document editor with a "JSON" escape hatch: the
 * raw-text editor (FileTextEditor) for edits the structured view can't make.
 * Switching back remounts the structured editor on the latest text.
 */

import React, { useState, type ReactElement } from "react";
import { SegmentedControl, Stack } from "@mantine/core";
import { FileTextEditor } from "../project/ProjectUI";
import type { ProjectFileKind } from "../project/project";

interface Props {
  path: string;
  kind: ProjectFileKind;
  text: string;
  onSave(text: string): void;
  children(): ReactElement;
}

export function DocFrame({ path, kind, text, onSave, children }: Props): ReactElement {
  const [view, setView] = useState<"structured" | "json">("structured");
  const [gen, setGen] = useState(0);
  return (
    <Stack gap={0} style={{ height: "100%" }}>
      <div key={gen} style={{ flex: 1, minHeight: 0, overflow: "hidden" }}>
        {view === "json" ? <FileTextEditor path={path} kind={kind} text={text} onApply={onSave} /> : children()}
      </div>
      <div style={{ display: "flex", justifyContent: "flex-end", padding: "2px 8px", borderTop: "1px solid var(--mantine-color-gray-3)" }}>
        <SegmentedControl
          size="xs"
          value={view}
          onChange={(v) => { setView(v as "structured" | "json"); setGen((g) => g + 1); }}
          data={[{ value: "structured", label: "Editor" }, { value: "json", label: "JSON" }]}
          data-testid="doc-view-toggle"
          aria-label={`View of ${path}`}
        />
      </div>
    </Stack>
  );
}
