/**
 * check-schema.ts
 *
 * Runtime validation of Aaron fixture JSON files against the TypeScript schema
 * types defined in src/schema/types.ts.
 *
 * Run via: npm --prefix apps/web run check:schema
 * Exit 0 = all checks passed. Exit 1 = at least one check failed.
 */

import * as fs from "fs";
import * as path from "path";

import type {
  F01FixtureDocument,
  Model,
  PortDescriptor,
  SignalSample,
  TestVector,
} from "../src/schema/types";
import { SCALAR_TYPES } from "../src/schema/types";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

let failures = 0;

function pass(message: string): void {
  console.log(`  PASS  ${message}`);
}

function fail(message: string): void {
  console.error(`  FAIL  ${message}`);
  failures++;
}

function check(condition: boolean, onPass: string, onFail: string): void {
  if (condition) {
    pass(onPass);
  } else {
    fail(onFail);
  }
}

// ---------------------------------------------------------------------------
// Structural validators
// ---------------------------------------------------------------------------

function checkPortDescriptor(port: unknown, context: string): void {
  if (typeof port !== "object" || port === null) {
    fail(`${context}: port must be an object`);
    return;
  }
  const p = port as Record<string, unknown>;
  check(
    typeof p["id"] === "string" && (p["id"] as string).length > 0,
    `${context}: id is a non-empty string`,
    `${context}: id must be a non-empty string`
  );
  check(
    p["direction"] === "in" || p["direction"] === "out",
    `${context}: direction is 'in' or 'out'`,
    `${context}: direction must be 'in' or 'out', got ${JSON.stringify(p["direction"])}`
  );
  check(
    (SCALAR_TYPES as readonly unknown[]).includes(p["signal_type"]),
    `${context}: signal_type is valid`,
    `${context}: signal_type must be one of ${SCALAR_TYPES.join("|")}, got ${JSON.stringify(p["signal_type"])}`
  );
  check(
    typeof p["direct_feedthrough"] === "boolean",
    `${context}: direct_feedthrough is boolean`,
    `${context}: direct_feedthrough must be boolean`
  );
}

function checkModel(model: unknown): void {
  if (typeof model !== "object" || model === null) {
    fail("model must be an object");
    return;
  }
  const m = model as Record<string, unknown>;

  check(
    typeof m["id"] === "string" && (m["id"] as string).length > 0,
    "model.id is a non-empty string",
    "model.id must be a non-empty string"
  );
  check(
    typeof m["name"] === "string",
    "model.name is a string",
    "model.name must be a string"
  );
  check(
    Array.isArray(m["blocks"]),
    "model.blocks is an array",
    "model.blocks must be an array"
  );
  check(
    Array.isArray(m["connections"]),
    "model.connections is an array",
    "model.connections must be an array"
  );

  if (!Array.isArray(m["blocks"])) return;

  // Collect all port IDs for connection validation.
  const portIds = new Set<string>();
  for (const block of m["blocks"] as unknown[]) {
    if (typeof block !== "object" || block === null) {
      fail("each block must be an object");
      continue;
    }
    const b = block as Record<string, unknown>;
    check(
      typeof b["id"] === "string" && (b["id"] as string).length > 0,
      `block '${b["id"]}': id is a non-empty string`,
      `block must have a non-empty string id`
    );
    check(
      typeof b["kind"] === "string",
      `block '${b["id"]}': kind is a string`,
      `block '${b["id"]}': kind must be a string`
    );
    check(
      Array.isArray(b["ports"]),
      `block '${b["id"]}': ports is an array`,
      `block '${b["id"]}': ports must be an array`
    );
    if (Array.isArray(b["ports"])) {
      for (const port of b["ports"] as unknown[]) {
        checkPortDescriptor(port, `block '${b["id"]}' port`);
        const portObj = port as Record<string, unknown>;
        if (typeof portObj["id"] === "string") {
          portIds.add(portObj["id"] as string);
        }
      }
    }
  }

  // Validate connections reference known port IDs.
  if (Array.isArray(m["connections"])) {
    for (const conn of m["connections"] as unknown[]) {
      const c = conn as Record<string, unknown>;
      check(
        typeof c["id"] === "string" && (c["id"] as string).length > 0,
        `connection '${c["id"]}': id is a non-empty string`,
        `connection must have a non-empty string id`
      );
      check(
        portIds.has(c["from_port"] as string),
        `connection '${c["id"]}': from_port '${c["from_port"]}' exists`,
        `connection '${c["id"]}': from_port '${c["from_port"]}' not found in model`
      );
      check(
        portIds.has(c["to_port"] as string),
        `connection '${c["id"]}': to_port '${c["to_port"]}' exists`,
        `connection '${c["id"]}': to_port '${c["to_port"]}' not found in model`
      );
    }
  }
}

function checkSignalSample(sample: unknown, context: string): void {
  if (typeof sample !== "object" || sample === null) {
    fail(`${context}: sample must be an object`);
    return;
  }
  const s = sample as Record<string, unknown>;
  check(
    typeof s["tick"] === "string" && /^[0-9]+$/.test(s["tick"] as string),
    `${context}: tick is a decimal string`,
    `${context}: tick must be a non-negative decimal string`
  );
  check(
    typeof s["value"] === "number" || typeof s["value"] === "boolean",
    `${context}: value is number or boolean`,
    `${context}: value must be a number or boolean`
  );
}

function checkTestVector(tv: unknown, context: string): void {
  if (typeof tv !== "object" || tv === null) {
    fail(`${context}: test vector must be an object`);
    return;
  }
  const t = tv as Record<string, unknown>;
  check(
    typeof t["id"] === "string",
    `${context}.id is a string`,
    `${context}.id must be a string`
  );
  check(
    typeof t["description"] === "string",
    `${context}.description is a string`,
    `${context}.description must be a string`
  );
  check(
    typeof t["must_pass"] === "boolean",
    `${context}.must_pass is boolean`,
    `${context}.must_pass must be boolean`
  );
  check(
    typeof t["inputs"] === "object" && t["inputs"] !== null,
    `${context}.inputs is an object`,
    `${context}.inputs must be an object`
  );
  check(
    typeof t["expected"] === "object" && t["expected"] !== null,
    `${context}.expected is an object`,
    `${context}.expected must be an object`
  );

  // Validate samples.
  for (const [portId, sample] of Object.entries(
    (t["inputs"] ?? {}) as Record<string, unknown>
  )) {
    checkSignalSample(sample, `${context}.inputs['${portId}']`);
  }
  for (const [portId, sample] of Object.entries(
    (t["expected"] ?? {}) as Record<string, unknown>
  )) {
    checkSignalSample(sample, `${context}.expected['${portId}']`);
  }

  // must_fail_at_tick is optional.
  if ("must_fail_at_tick" in t) {
    check(
      typeof t["must_fail_at_tick"] === "string" &&
        /^[0-9]+$/.test(t["must_fail_at_tick"] as string),
      `${context}.must_fail_at_tick is a decimal string`,
      `${context}.must_fail_at_tick must be a decimal string`
    );
  }
}

// ---------------------------------------------------------------------------
// F01 fixture validation
// ---------------------------------------------------------------------------

function validateF01(fixtureJson: string): void {
  console.log("\n── F01 real-c-pipeline ──────────────────────────────────────");

  let fixture: unknown;
  try {
    fixture = JSON.parse(fixtureJson);
  } catch (e) {
    fail(`F01 fixture JSON parse error: ${e}`);
    return;
  }

  if (typeof fixture !== "object" || fixture === null) {
    fail("fixture must be a JSON object");
    return;
  }

  const f = fixture as Record<string, unknown>;

  // Top-level fields.
  check(
    f["fixture_id"] === "f01-real-c-pipeline",
    "fixture_id === 'f01-real-c-pipeline'",
    `fixture_id must be 'f01-real-c-pipeline', got ${JSON.stringify(f["fixture_id"])}`
  );
  check(
    typeof f["description"] === "string",
    "description is a string",
    "description must be a string"
  );

  // Manifest.
  const manifest = f["manifest"] as Record<string, unknown> | undefined;
  check(
    manifest?.["schema_version"] === "aaron/1.0.0",
    "manifest.schema_version === 'aaron/1.0.0'",
    `manifest.schema_version must be 'aaron/1.0.0', got ${JSON.stringify(manifest?.["schema_version"])}`
  );

  // Model.
  checkModel(f["model"]);

  // Block counts for the nested-subtraction graph.
  if (Array.isArray((f["model"] as Record<string, unknown>)?.["blocks"])) {
    const blocks = (f["model"] as Record<string, unknown>)[
      "blocks"
    ] as Record<string, unknown>[];
    const inports = blocks.filter((b) => b["kind"] === "inport");
    const subtracts = blocks.filter((b) => b["kind"] === "subtract");
    const outports = blocks.filter((b) => b["kind"] === "outport");
    check(
      inports.length === 3,
      `model has 3 inport blocks (got ${inports.length})`,
      `model must have 3 inport blocks, got ${inports.length}`
    );
    check(
      subtracts.length === 2,
      `model has 2 subtract blocks (got ${subtracts.length})`,
      `model must have 2 subtract blocks, got ${subtracts.length}`
    );
    check(
      outports.length === 1,
      `model has 1 outport block (got ${outports.length})`,
      `model must have 1 outport block, got ${outports.length}`
    );
  }

  // Test vectors.
  check(
    Array.isArray(f["test_vectors"]) &&
      (f["test_vectors"] as unknown[]).length === 2,
    "test_vectors has 2 entries",
    `test_vectors must have 2 entries, got ${Array.isArray(f["test_vectors"]) ? (f["test_vectors"] as unknown[]).length : "non-array"}`
  );
  if (Array.isArray(f["test_vectors"])) {
    for (let i = 0; i < (f["test_vectors"] as unknown[]).length; i++) {
      checkTestVector(
        (f["test_vectors"] as unknown[])[i],
        `test_vectors[${i}]`
      );
    }
  }

  // Key arithmetic invariants.
  check(
    f["expected_result"] === 5,
    "expected_result === 5  (a - (b - c) = 10 - (7 - 2) = 5)",
    `expected_result must be 5, got ${f["expected_result"]}`
  );
  check(
    f["wrong_result_from_reassociation"] === 1,
    "wrong_result_from_reassociation === 1  ((a - b) - c = 1)",
    `wrong_result_from_reassociation must be 1, got ${f["wrong_result_from_reassociation"]}`
  );
  check(
    f["expected_result"] !== f["wrong_result_from_reassociation"],
    "correct (5) ≠ wrong (1) — non-reassociation proven",
    "expected_result and wrong_result_from_reassociation must differ"
  );

  // The first test vector must be must_pass=true with expected value 5.
  if (Array.isArray(f["test_vectors"]) && (f["test_vectors"] as unknown[]).length > 0) {
    const tv0 = (f["test_vectors"] as Record<string, unknown>[])[0];
    check(
      tv0["must_pass"] === true,
      "test_vectors[0].must_pass === true",
      "test_vectors[0].must_pass must be true"
    );
    const exp0 = tv0["expected"] as Record<string, Record<string, unknown>>;
    const resultSample = exp0?.["port-result-in"];
    check(
      resultSample?.["value"] === 5,
      "test_vectors[0].expected['port-result-in'].value === 5",
      `test_vectors[0] expected value must be 5, got ${JSON.stringify(resultSample?.["value"])}`
    );
  }

  // The second test vector must be must_pass=false (failing case).
  if (Array.isArray(f["test_vectors"]) && (f["test_vectors"] as unknown[]).length > 1) {
    const tv1 = (f["test_vectors"] as Record<string, unknown>[])[1];
    check(
      tv1["must_pass"] === false,
      "test_vectors[1].must_pass === false (wrong-expectation case)",
      "test_vectors[1].must_pass must be false"
    );
    const exp1 = tv1["expected"] as Record<string, Record<string, unknown>>;
    const resultSample1 = exp1?.["port-result-in"];
    check(
      resultSample1?.["value"] === 1,
      "test_vectors[1].expected['port-result-in'].value === 1 (wrong expectation)",
      `test_vectors[1] expected value must be 1, got ${JSON.stringify(resultSample1?.["value"])}`
    );
  }

  // Type-level binding consistency: cast to F01FixtureDocument to verify TS types compile.
  const _typed: F01FixtureDocument = fixture as F01FixtureDocument;
  void _typed;
  pass("TypeScript type binding: F01FixtureDocument compiles");
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

const WORKSPACE_ROOT = path.resolve(__dirname, "../../..");
const FIXTURES_DIR = path.join(WORKSPACE_ROOT, "fixtures");

console.log("Aaron schema binding check");
console.log(`  workspace root : ${WORKSPACE_ROOT}`);
console.log(`  fixtures dir   : ${FIXTURES_DIR}`);

// Validate F01 fixture.
const f01Path = path.join(FIXTURES_DIR, "f01-real-c-pipeline.json");
if (!fs.existsSync(f01Path)) {
  console.error(`\nFAIL  fixture not found: ${f01Path}`);
  process.exit(1);
}
validateF01(fs.readFileSync(f01Path, "utf-8"));

// Summary.
console.log("\n────────────────────────────────────────────────────────────");
if (failures === 0) {
  console.log(`PASS  All checks passed`);
  process.exit(0);
} else {
  console.error(`FAIL  ${failures} check(s) failed`);
  process.exit(1);
}
