/**
 * Aaron IndexedDB persistence layer — T06.
 *
 * Implements compare-and-swap saves so that a second browser tab cannot
 * silently overwrite a newer revision (ARN-PROJ-002, ARN-PROJ-001.04).
 *
 * Database schema (v1):
 *   Store "projects"  — keyPath: "project_id"
 *     { project_id, document_revision, document_json, saved_at }
 *   Store "layout"    — keyPath: "project_id"
 *     { project_id, layout_json, saved_at }
 *
 * Requirements: ARN-PROJ-001, ARN-PROJ-002, ARN-PROJ-001.02, ARN-PROJ-001.04,
 *               ARN-PROJ-001.12.
 */

import type { ProjectDocument, TaskConfigRecord } from "../schema/types";
import { SCHEMA_VERSION } from "../schema/types";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const DB_NAME = "aaron-projects";
const DB_VERSION = 1;
const STORE_PROJECTS = "projects";
const STORE_LAYOUT = "layout";

// ---------------------------------------------------------------------------
// Error types
// ---------------------------------------------------------------------------

/** Thrown when another tab has committed a newer document revision. */
export class ConflictError extends Error {
  constructor(
    public readonly projectId: string,
    public readonly storedRevision: string,
    public readonly expectedRevision: string
  ) {
    super(
      `Project "${projectId}" conflict: stored revision ${storedRevision} ` +
        `does not match expected ${expectedRevision}. Another tab may have saved.`
    );
    this.name = "ConflictError";
  }
}

/** Thrown when IndexedDB storage quota is exhausted. */
export class QuotaError extends Error {
  constructor(public readonly projectId: string, cause?: unknown) {
    super(`Storage quota exceeded while saving project "${projectId}".`);
    this.name = "QuotaError";
    if (cause) {
      (this as unknown as { cause: unknown }).cause = cause;
    }
  }
}

/** Thrown when the stored document uses a schema version the app does not support. */
export class NewerSchemaError extends Error {
  constructor(
    public readonly found: string,
    public readonly supported: string
  ) {
    super(
      `Project uses schema version "${found}" which is newer than supported "${supported}". ` +
        "Open with a newer version of Aaron."
    );
    this.name = "NewerSchemaError";
  }
}

// ---------------------------------------------------------------------------
// Row types (internal)
// ---------------------------------------------------------------------------

interface ProjectRow {
  project_id: string;
  document_revision: string;
  document_json: string;
  saved_at: string; // ISO 8601 — excluded from semantic identity
}

interface LayoutRow {
  project_id: string;
  layout_json: string;
  saved_at: string;
}

// ---------------------------------------------------------------------------
// Database lifecycle
// ---------------------------------------------------------------------------

let _db: IDBDatabase | null = null;

/** Open (and create/migrate) the Aaron project database. */
export function openAaronDb(): Promise<IDBDatabase> {
  if (_db) return Promise.resolve(_db);

  return new Promise<IDBDatabase>((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);

    req.onupgradeneeded = (event) => {
      const db = (event.target as IDBOpenDBRequest).result;
      if (!db.objectStoreNames.contains(STORE_PROJECTS)) {
        db.createObjectStore(STORE_PROJECTS, { keyPath: "project_id" });
      }
      if (!db.objectStoreNames.contains(STORE_LAYOUT)) {
        db.createObjectStore(STORE_LAYOUT, { keyPath: "project_id" });
      }
    };

    req.onsuccess = (event) => {
      _db = (event.target as IDBOpenDBRequest).result;
      resolve(_db!);
    };

    req.onerror = () => reject(req.error);
  });
}

/** Close and clear the cached database handle (for tests). */
export function closeAaronDb(): void {
  _db?.close();
  _db = null;
}

// ---------------------------------------------------------------------------
// Project CRUD
// ---------------------------------------------------------------------------

/**
 * Load the most recently saved project document for `projectId`.
 *
 * Returns `null` if no project with that ID is stored.
 * Throws `NewerSchemaError` if the stored document uses a newer schema version.
 */
export async function loadProject(
  projectId: string
): Promise<ProjectDocument | null> {
  const db = await openAaronDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_PROJECTS, "readonly");
    const store = tx.objectStore(STORE_PROJECTS);
    const req = store.get(projectId);
    req.onsuccess = () => {
      if (!req.result) {
        resolve(null);
        return;
      }
      const row = req.result as ProjectRow;
      let doc: ProjectDocument;
      try {
        doc = JSON.parse(row.document_json) as ProjectDocument;
      } catch {
        reject(new Error(`Stored project "${projectId}" has invalid JSON.`));
        return;
      }
      // Check schema version — newer schema must not be opened silently.
      if (
        doc.manifest?.schema_version &&
        compareSchemaVersions(doc.manifest.schema_version, SCHEMA_VERSION) > 0
      ) {
        reject(
          new NewerSchemaError(doc.manifest.schema_version, SCHEMA_VERSION)
        );
        return;
      }
      resolve(doc);
    };
    req.onerror = () => reject(req.error);
  });
}

/**
 * Save a project document with compare-and-swap revision semantics.
 *
 * Before writing, the stored revision is compared to `expectedRevision`:
 * - If they match (or the project does not exist yet): save and return the
 *   new revision string.
 * - If they differ: throw `ConflictError` without writing.
 * - On quota exhaustion: throw `QuotaError` leaving the last revision intact.
 *
 * The `document_revision` in `doc.manifest` is incremented automatically;
 * callers must not pre-increment it.
 */
export async function saveProject(
  doc: ProjectDocument,
  expectedRevision: string
): Promise<string> {
  const db = await openAaronDb();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_PROJECTS, "readwrite");
    const store = tx.objectStore(STORE_PROJECTS);

    const getReq = store.get(doc.manifest.project_id);
    getReq.onsuccess = () => {
      const existing = getReq.result as ProjectRow | undefined;

      // Compare-and-swap: existing revision must match expected.
      const storedRevision = existing?.document_revision ?? "0";
      if (storedRevision !== expectedRevision) {
        tx.abort();
        reject(
          new ConflictError(
            doc.manifest.project_id,
            storedRevision,
            expectedRevision
          )
        );
        return;
      }

      // Increment the document revision.
      const prevRevNum = parseInt(storedRevision, 10) || 0;
      const newRevision = String(prevRevNum + 1);
      const updatedDoc: ProjectDocument = {
        ...doc,
        manifest: {
          ...doc.manifest,
          document_revision: newRevision,
        },
      };

      const row: ProjectRow = {
        project_id: updatedDoc.manifest.project_id,
        document_revision: newRevision,
        document_json: JSON.stringify(updatedDoc),
        saved_at: new Date().toISOString(),
      };

      const putReq = store.put(row);
      putReq.onsuccess = () => resolve(newRevision);
      putReq.onerror = () => {
        // QuotaExceededError maps to our QuotaError type.
        const err = putReq.error;
        if (err && err.name === "QuotaExceededError") {
          reject(new QuotaError(doc.manifest.project_id, err));
        } else {
          reject(err);
        }
      };
    };

    getReq.onerror = () => reject(getReq.error);

    tx.onerror = (ev) => {
      // If the transaction was deliberately aborted (ConflictError) the
      // rejection is already queued; swallow the transaction error here.
      if (ev.target === tx && tx.error?.name === "AbortError") return;
      reject(tx.error);
    };
  });
}

// ---------------------------------------------------------------------------
// New project factory
// ---------------------------------------------------------------------------

/**
 * Create a minimal new project document with a stable ID, an empty model,
 * an empty dictionary and the default 10 ms task (ARN-PROJ-001).
 *
 * Does NOT save to IndexedDB; call `saveProject(doc, "0")` to persist it.
 */
export function createNewProject(projectId?: string): ProjectDocument {
  const pid =
    projectId ?? `proj-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  const task: TaskConfigRecord = {
    id: `${pid}-task-10ms`,
    name: "task_10ms",
    period_us: 10_000,
    offset_us: 0,
  };
  return {
    manifest: {
      schema_version: SCHEMA_VERSION,
      project_id: pid,
      document_revision: "0", // will be incremented on first save
      entry_function: null,
      created_at: new Date().toISOString(),
    },
    models: [
      {
        id: `${pid}-model-default`,
        name: "Model",
        blocks: [],
        connections: [],
      },
    ],
    dictionaries: [],
    tasks: [task],
    test_suites: [],
    configs: [],
  };
}

// ---------------------------------------------------------------------------
// Schema version helpers
// ---------------------------------------------------------------------------

/**
 * Compare two `"namespace/N.M.P"` schema version strings.
 * Returns:
 *   -1 if `a` is older than `b`
 *    0 if equal
 *   +1 if `a` is newer than `b`
 */
export function compareSchemaVersions(a: string, b: string): -1 | 0 | 1 {
  const pa = parseSemver(a);
  const pb = parseSemver(b);
  for (let i = 0; i < 3; i++) {
    if (pa[i] < pb[i]) return -1;
    if (pa[i] > pb[i]) return 1;
  }
  return 0;
}

function parseSemver(version: string): [number, number, number] {
  const numeric = version.split("/")[1] ?? "0.0.0";
  const parts = numeric.split(".").map((s) => parseInt(s, 10) || 0);
  return [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0];
}
