/**
 * Browser storage for projects: one IndexedDB record per project name, plus
 * the name of the last opened project in localStorage.
 */

import type { Project } from "./project";

const DB_NAME = "aaron-workspace";
const STORE = "projects";
const LAST_KEY = "aaron-last-project";

/** A stored project and when it was last saved (absent on old records). */
export interface StoredProject extends Project {
  savedAt?: number;
}

let dbPromise: Promise<IDBDatabase> | null = null;

function db(): Promise<IDBDatabase> {
  dbPromise ??= new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => { dbPromise = null; reject(req.error); };
  });
  return dbPromise;
}

async function run<T>(mode: IDBTransactionMode, op: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const tx = (await db()).transaction(STORE, mode);
  const req = op(tx.objectStore(STORE));
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve(req.result);
    tx.onerror = tx.onabort = () => reject(tx.error ?? req.error);
  });
}

/** Write a record as is (no timestamp, does not become the last project). */
export async function putProject(p: StoredProject): Promise<void> {
  await run("readwrite", (s) => s.put(p, p.proj.name));
}

export async function saveProject(p: Project): Promise<void> {
  await putProject({ proj: p.proj, contents: p.contents, savedAt: Date.now() });
  localStorage.setItem(LAST_KEY, p.proj.name);
}

export async function loadProject(name: string): Promise<Project | null> {
  const r = await run("readonly", (s) => s.get(name) as IDBRequest<StoredProject | undefined>);
  return r ? { proj: r.proj, contents: r.contents } : null;
}

/** Every stored project, most recently saved first. */
// ponytail: reads every project's contents; keep a separate metadata store if this gets slow.
export async function listProjects(): Promise<StoredProject[]> {
  const all = await run("readonly", (s) => s.getAll() as IDBRequest<StoredProject[]>);
  return all.sort((a, b) => (b.savedAt ?? 0) - (a.savedAt ?? 0) || a.proj.name.localeCompare(b.proj.name));
}

export async function deleteProject(name: string): Promise<void> {
  await run("readwrite", (s) => s.delete(name));
}

export function lastProjectName(): string | null {
  return localStorage.getItem(LAST_KEY);
}
