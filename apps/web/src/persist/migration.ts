/**
 * Project schema migration helpers — T06.
 *
 * Requirements: ARN-PROJ-003, ARN-PROJ-001.09.
 */

import { SCHEMA_VERSION } from "../schema/types";
import { compareSchemaVersions, NewerSchemaError } from "./indexeddb";

export { NewerSchemaError };

/**
 * Detect the schema version embedded in a project document JSON string.
 *
 * Returns the version string, or `null` if it cannot be found.
 */
export function detectSchemaVersion(documentJson: string): string | null {
  try {
    const obj = JSON.parse(documentJson) as Record<string, unknown>;
    // ProjectDocument wraps the manifest under "manifest".
    const manifest = obj["manifest"] as Record<string, unknown> | undefined;
    if (typeof manifest?.["schema_version"] === "string") {
      return manifest["schema_version"];
    }
    // Top-level schema_version (some fixture formats).
    if (typeof obj["schema_version"] === "string") {
      return obj["schema_version"] as string;
    }
  } catch {
    // ignore parse errors
  }
  return null;
}

/**
 * Check whether a project document uses a schema version newer than supported.
 *
 * Throws `NewerSchemaError` if the document is too new to open.
 * Returns `void` if the version is current or older (or unknown).
 */
export function checkSchemaVersion(documentJson: string): void {
  const found = detectSchemaVersion(documentJson);
  if (found && compareSchemaVersions(found, SCHEMA_VERSION) > 0) {
    throw new NewerSchemaError(found, SCHEMA_VERSION);
  }
}
