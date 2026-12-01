/**
 * Requirement links (Requirements Toolbox style): a requirement is
 * implemented by model blocks and verified by test cases.
 */

import { parseModelFile, type Project } from "./project";

export type Link =
  | { type: "implements"; model: string; block: string }
  | { type: "verifies"; test: string; case: string };

export interface Requirement {
  id: string;
  title?: string;
  text: string;
  links?: Link[];
}

/** Every requirement in the project with the file it lives in. */
export function projectRequirements(p: Project): { path: string; req: Requirement }[] {
  return p.proj.files
    .filter((f) => f.kind === "requirement")
    .flatMap((f) => {
      try {
        const doc = JSON.parse(p.contents[f.path] ?? "{}") as { requirements?: Requirement[] };
        return (doc.requirements ?? []).map((req) => ({ path: f.path, req }));
      } catch {
        return [];
      }
    });
}

/** Block ids (and names) of a model file, or null if it is missing/unreadable. */
export function modelBlocks(p: Project, model: string): Map<string, string> | null {
  if (p.contents[model] === undefined) return null;
  try {
    return new Map(parseModelFile(p.contents[model]).model.blocks.map((b) => [b.id, b.name]));
  } catch {
    return null;
  }
}

/** Case ids of a test file, or null if it is missing/unreadable. */
export function testCases(p: Project, test: string): string[] | null {
  if (p.contents[test] === undefined) return null;
  try {
    return ((JSON.parse(p.contents[test]) as { cases?: { id: string }[] }).cases ?? []).map((c) => c.id);
  } catch {
    return null;
  }
}

/** True when the link's target still exists. */
export function linkValid(p: Project, l: Link): boolean {
  return l.type === "implements" ? !!modelBlocks(p, l.model)?.has(l.block) : !!testCases(p, l.test)?.includes(l.case);
}

/** Requirement IDs linked to each case of `test`. */
export function reqsByCase(p: Project, test: string): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const { req } of projectRequirements(p))
    for (const l of req.links ?? [])
      if (l.type === "verifies" && l.test === test) (out[l.case] ??= []).push(req.id);
  return out;
}

/** Requirements implemented by block `block` of `model`. */
export function reqsOfBlock(p: Project, model: string, block: string): Requirement[] {
  return projectRequirements(p)
    .map((r) => r.req)
    .filter((r) => (r.links ?? []).some((l) => l.type === "implements" && l.model === model && l.block === block));
}
