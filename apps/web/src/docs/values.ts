/**
 * Typed scalar values as users type them (dictionary cells, stimulus grids).
 * Mirrors the engine's `SignalValue::from_json` rules so errors show up while
 * editing instead of at run time.
 */

import type { ScalarType } from "../schema/types";

const INT_RANGE: Partial<Record<ScalarType, [number, number]>> = {
  i8: [-128, 127], u8: [0, 255], i16: [-32768, 32767], u16: [0, 65535],
  i32: [-2147483648, 2147483647], u32: [0, 4294967295],
  // ponytail: i64/u64 limits are not exactly representable in JS numbers; the
  // upper bounds round to 2^63 and 2^64 (written so, to make that explicit).
  i64: [-(2 ** 63), 2 ** 63], u64: [0, 2 ** 64],
};

export const isFloatType = (t: ScalarType) => t === "f32" || t === "f64";

/** Range of an integer type, or null for bool/float. */
export function intRange(t: ScalarType): [number, number] | null {
  return INT_RANGE[t] ?? null;
}

export type Parsed = { ok: true; value: number | boolean } | { ok: false; error: string };

/** Parse `text` as a value of type `t`. */
export function parseValue(text: string, t: ScalarType): Parsed {
  const s = text.trim();
  if (t === "bool") {
    if (["true", "1"].includes(s.toLowerCase())) return { ok: true, value: true };
    if (["false", "0"].includes(s.toLowerCase())) return { ok: true, value: false };
    return { ok: false, error: "enter true or false" };
  }
  const n = Number(s);
  if (s === "" || !Number.isFinite(n)) return { ok: false, error: "enter a finite number" };
  const r = intRange(t);
  if (r) {
    if (!Number.isInteger(n)) return { ok: false, error: `${t} needs a whole number` };
    if (n < r[0] || n > r[1]) return { ok: false, error: `out of ${t} range [${r[0]}, ${r[1]}]` };
  } else if (t === "f32" && Math.abs(n) > 3.4028234663852886e38) {
    return { ok: false, error: "out of f32 range" };
  }
  return { ok: true, value: n };
}

/** Display form of a stored value. */
export const showValue = (v: unknown): string => (v === undefined || v === null ? "" : String(v));

/** C identifier check (names, C symbols). */
export const isCIdent = (s: string) => /^[A-Za-z_][A-Za-z0-9_]*$/.test(s);
