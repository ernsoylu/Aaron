/**
 * Browser storage for projects: one IndexedDB record per project name, plus
 * the name of the last opened project in localStorage.
 */

import type { Project } from "./project";

const DB_NAME = "aaron-workspace";
const STORE = "projects";
const LAST_KEY = "aaron-last-project";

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

export async function saveProject(p: Project): Promise<void> {
  await run("readwrite", (s) => s.put(p, p.proj.name));
  localStorage.setItem(LAST_KEY, p.proj.name);
}

export async function loadProject(name: string): Promise<Project | null> {
  return (await run("readonly", (s) => s.get(name) as IDBRequest<Project | undefined>)) ?? null;
}

export async function listProjects(): Promise<string[]> {
  return (await run("readonly", (s) => s.getAllKeys())).map(String).sort();
}

export function lastProjectName(): string | null {
  return localStorage.getItem(LAST_KEY);
}
