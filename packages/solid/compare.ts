import type { Element, Key } from "../ui/jsx-runtime";
import type { Style } from "../protocol";

export function equal(a: any, b: any): boolean {
  if (a === b) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i] && !equal(a[i], b[i])) return false;
    return true;
  }
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every((k) => Object.hasOwn(b, k) && equal(a[k], b[k]));
}
// Compare the fixed ABI 8 fields directly. The schema assertion in the
// Postcard writer guards this list, and tests exercise every field.
export function sameStyle(a: Style, b: Style) {
  return (
    a === b ||
    (a.background === b.background &&
      a.color === b.color &&
      a.border === b.border &&
      a.hover === b.hover &&
      a.width === b.width &&
      a.height === b.height &&
      a.flex === b.flex &&
      a.center === b.center &&
      a.align_start === b.align_start &&
      a.gap === b.gap &&
      a.radius === b.radius &&
      a.size === b.size &&
      a.wrap === b.wrap &&
      a.bold === b.bold &&
      a.mono === b.mono &&
      a.drag === b.drag &&
      a.scroll === b.scroll &&
      a.tooltip === b.tooltip &&
      a.padding[0] === b.padding[0] &&
      a.padding[1] === b.padding[1] &&
      equal(a.position, b.position))
  );
}
export function keyed(nodes: { key?: Key }[]) {
  const keys = new Map<Key, number>();
  for (let i = 0; i < nodes.length; i++) {
    const k = nodes[i].key;
    if (k == null || keys.has(k)) return;
    keys.set(k, i);
  }
  return keys;
}
export function shape({ kind }: Element) {
  if (typeof kind === "string") return kind;
  if ("Input" in kind) return "input:" + kind.Input.key;
  if ("Terminal" in kind) return "terminal:" + kind.Terminal.id;
  return Object.keys(kind)[0];
}
