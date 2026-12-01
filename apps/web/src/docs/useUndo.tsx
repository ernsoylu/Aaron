/**
 * One-step undo for destructive edits in the document editors (they save on
 * every change, so a delete is otherwise permanent). Returns the status line
 * to render and a setter: `offer({ label, restore })` after deleting.
 */

import { useEffect, useState, type ReactElement } from "react";
import { Button, Group, Text } from "@mantine/core";

export interface UndoOffer {
  /** What happened, e.g. "Deleted case case_2". */
  label: string;
  restore(): void;
}

const UNDO_MS = 10_000;

export function useUndo(): [ReactElement | null, (o: UndoOffer | null) => void] {
  const [offer, setOffer] = useState<UndoOffer | null>(null);
  useEffect(() => {
    if (!offer) return;
    const t = window.setTimeout(() => setOffer(null), UNDO_MS);
    return () => window.clearTimeout(t);
  }, [offer]);
  const bar = offer && (
    <Group gap="xs" wrap="nowrap" role="status" data-testid="undo-bar">
      <Text size="xs" c="dimmed" truncate>{offer.label}.</Text>
      <Button
        size="compact-xs"
        variant="light"
        onClick={() => { offer.restore(); setOffer(null); }}
        data-testid="undo-btn"
      >
        Undo
      </Button>
    </Group>
  );
  return [bar, setOffer];
}
