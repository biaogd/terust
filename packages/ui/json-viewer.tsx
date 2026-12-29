/** @jsxImportSource @terust/ui */
import { createSignal } from "solid-js";
import { getTheme } from "./theme";
import { Button, Search } from "./components";
import { Row, Column, Text, ScrollView } from "./primitives";

export function createJsonViewer({
  expandDepth = 1,
  pageSize = 32,
}: { expandDepth?: number; pageSize?: number } = {}) {
  if (
    !Number.isInteger(expandDepth) ||
    expandDepth < 0 ||
    !Number.isInteger(pageSize) ||
    pageSize < 1 ||
    pageSize > 64
  )
    throw Error("Invalid JSON viewer options");
  const [query, setQuery] = createSignal(""),
    [offset, setOffset] = createSignal(0),
    [overrides, setOverrides] = createSignal(new Map<string, boolean>());
  const expanded = (path: string, depth: number) => overrides().get(path) ?? depth < expandDepth;
  function toggle(path: string, depth: number) {
    setOverrides(new Map(overrides()).set(path, !expanded(path, depth)));
  }
  function search(text: string) {
    setQuery(text);
    setOffset(0);
  }
  function reset() {
    search("");
    setOverrides(new Map());
  }
  return { query, offset, setOffset, expanded, toggle, search, reset, pageSize };
}
type State = ReturnType<typeof createJsonViewer>;
type Line = {
  path: string;
  key: string;
  depth: number;
  branch: boolean;
  opened: boolean;
  preview: string;
  kind: string;
};
function clip(s: string, n: number) {
  if (s.length <= n) return s;
  const last = s.charCodeAt(n - 1);
  return s.slice(0, last >= 0xd800 && last <= 0xdbff ? n - 1 : n) + "…";
}
const escapeKey = (s: string) => s.replace(/~/g, "~0").replace(/\//g, "~1");

// Bound the rendered page, traversal and nesting independently. A collapsed
// branch is never walked unless searching. JSON Pointer paths avoid collisions.
function pageOf(value: unknown, state: State, from: number) {
  const needle = state.query().toLowerCase(),
    lines: Line[] = [];
  const ancestors = new Set<object>();
  let total = 0,
    visited = 0,
    truncated = false;
  function visit(v: unknown, key: string, path: string, depth: number) {
    if (++visited > 1024 || depth > 32) {
      truncated = true;
      return;
    }
    const obj = typeof v === "object" && v !== null ? v : null;
    const cycle = obj != null && ancestors.has(obj);
    const keys = obj && !cycle ? Object.keys(obj) : [];
    const branch = keys.length > 0,
      opened = branch && state.expanded(path, depth);
    const match = needle && typeof v === "string" ? v.toLowerCase().indexOf(needle) : -1;
    const start = match > 420 ? match - 40 : 0;
    const preview = cycle
      ? "[Circular]"
      : obj
        ? Array.isArray(obj)
          ? "[" + obj.length + "]"
          : "{" + keys.length + "}"
        : typeof v === "string"
          ? clip(JSON.stringify(clip(start ? "…" + v.slice(start) : v, 480)), 960)
          : String(v);
    if (
      !needle ||
      match >= 0 ||
      key.toLowerCase().includes(needle) ||
      (!obj && typeof v !== "string" && preview.toLowerCase().includes(needle))
    ) {
      if (total >= from && lines.length < state.pageSize)
        lines.push({ path, key, depth, branch, opened, preview, kind: typeof v });
      total++;
    }
    if (obj && branch && (opened || needle)) {
      ancestors.add(obj);
      for (const k of keys) {
        visit((obj as Record<string, unknown>)[k], k, path + "/" + escapeKey(k), depth + 1);
        if (visited > 1024) break;
      }
      ancestors.delete(obj);
    }
  }
  visit(value, "$", "", 0);
  return { lines, total, truncated };
}

export function JsonViewer({
  id,
  value,
  state,
  searchable = true,
}: {
  id: string;
  value: unknown;
  state: State;
  searchable?: boolean;
}) {
  const t = getTheme();
  let from = state.offset(),
    page = pageOf(value, state, from);
  // A live update may remove the last page. Clamp without writing a signal during render.
  if (from > 0 && from >= page.total) {
    from = Math.floor(Math.max(0, page.total - 1) / state.pageSize) * state.pageSize;
    page = pageOf(value, state, from);
  }
  const { lines, total, truncated } = page,
    end = from + lines.length,
    search = !!state.query();
  return (
    <Column flex gap={t.spacing.sm}>
      {searchable && (
        <Row>
          <Search
            flex
            id={id + "-filter"}
            placeholder="Search keys and values"
            value={state.query()}
            onChange={state.search}
          />
        </Row>
      )}
      <ScrollView id={id} gap={t.spacing.xs}>
        {lines.map(({ path, key, depth, branch, opened, preview, kind }) => {
          const clickable = branch && !search;
          const label = search ? path || "$" : key;
          const color =
            kind === "string"
              ? t.accent
              : kind === "number"
                ? t.info
                : kind === "boolean"
                  ? t.purple
                  : t.muted;
          return (
            <Row
              key={path}
              alignStart
              gap={4}
              padding={[search ? 0 : Math.min(depth, 6) * 8, 3]}
              size={t.font.caption}
              hover={clickable ? t.hover : undefined}
              tooltip={clip(path || "$", 120)}
              onClick={clickable ? () => state.toggle(path, depth) : undefined}
            >
              <Text width={12} color={t.muted}>
                {clickable ? (opened ? "▾" : "▸") : ""}
              </Text>
              <Column flex gap={2}>
                <Text mono wrap color={t.foreground}>
                  {clip(label, 192)}
                </Text>
                <Text mono wrap color={color}>
                  {preview}
                </Text>
              </Column>
            </Row>
          );
        })}
        {!lines.length && <Text color={t.muted}>No matches</Text>}
      </ScrollView>
      {(from > 0 || total > state.pageSize) && (
        <Row gap={t.spacing.xs}>
          <Button disabled={from === 0} onClick={() => state.setOffset(Math.max(0, from - state.pageSize))}>
            Previous
          </Button>
          <Text size={t.font.caption} flex>
            {(total ? from + 1 : 0) + "–" + end + " / " + total}
          </Text>
          <Button disabled={end >= total} onClick={() => state.setOffset(end)}>
            Next
          </Button>
        </Row>
      )}
      {truncated && (
        <Text wrap size={t.font.caption} color={t.warning}>
          Preview limited to 1024 entries and 32 levels.
        </Text>
      )}
    </Column>
  );
}
