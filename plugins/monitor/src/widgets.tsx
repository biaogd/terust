/** @jsxImportSource @terust/solid */
import { createMemo } from "solid-js";
import type { NativeElement as Element } from "@terust/solid";
import {
  Row,
  Column,
  Text,
  Progress,
  CommandBar,
  DataTable,
  Icon,
  VirtualList,
  getTheme,
  palette,
  nativeElement,
} from "@terust/solid";
import type { Detail, Shot } from "./collect";
import { editorBackground } from "./design";
import { fmt, clock, m } from "./state";

export const memory = (n: number) => (n >= 1024 ? fmt(n / 1024, 2, " GiB") : fmt(n, 1, " MiB"));

export function processBar(s: Shot) {
  return nativeElement(
    <CommandBar
      title="Top processes"
      height={46}
      padding={[14, 0]}
      summary={
        <Text size={getTheme().font.caption} color={palette.muted}>
          {clock(s.time)}
        </Text>
      }
      search={{
        id: "filter",
        background: m.query ? editorBackground() : undefined,
        placeholder: "Find process",
        height: 30,
        value: m.query,
        onChange: (v) => {
          m.query = v;
          m.change();
        },
      }}
    />,
  );
}
export function processTable(s: Shot, w: number, h: number, procs: Detail["procs"]) {
  const compact = w < 560;
  const table = nativeElement(
    <DataTable
      id="processes"
      width={w - 2}
      rows={procs}
      rowKey={(v) => v.pid}
      query={m.query}
      searchText={(v) => v.pid + " " + v.user + " " + v.name}
      sort={m.sort}
      onSort={(sort) => {
        m.sort = sort;
        m.change();
      }}
      onRowClick={(v) => {
        m.pick(s.id);
        m.inspect = v.pid;
      }}
      padding={14}
      rowSize={12}
      rowHeight={h < 200 ? 29 : 33}
      headerHeight={30}
      headerBackground={palette.canvas}
      background={palette.panel}
      empty={
        <Text size={getTheme().font.caption} color={palette.muted}>
          {m.query ? "No matches in captured processes" : "No process data"}
        </Text>
      }
      columns={[
        { id: "name", title: "Process", sortBy: (v) => v.name, cell: (v) => <Text bold>{v.name}</Text> },
        {
          id: "pid",
          title: "PID",
          width: 63,
          sortBy: (v) => v.pid,
          cell: (v) => (
            <Text color={palette.muted} mono>
              {v.pid}
            </Text>
          ),
        },
        {
          id: "user",
          title: "User",
          width: compact ? 74 : 100,
          sortBy: (v) => v.user,
          cell: (v) => <Text color={palette.muted}>{v.user}</Text>,
        },
        {
          id: "cpu",
          title: "CPU",
          width: compact ? 65 : 115,
          defaultDescending: true,
          sortBy: (v) => v.cpu,
          cell: (v) => (
            <Row gap={6}>
              {!compact && (
                <Progress
                  value={(v.cpu || 0) / 100}
                  color={palette.accent}
                  background={palette.control}
                  radius={4}
                  width={48}
                  height={5}
                />
              )}
              {fmt(v.cpu, 1, "%")}
            </Row>
          ),
        },
        {
          id: "rss",
          title: "Memory",
          width: 85,
          defaultDescending: true,
          sortBy: (v) => v.rss,
          cell: (v) => memory(v.rss),
        },
      ]}
    />,
  );
  // All process rows use the same column layout, with no stripes or
  // selection. Share immutable styles before publishing this snapshot.
  const list = table.children.find(
    (c) =>
      typeof c.kind === "object" &&
      "Native" in c.kind &&
      typeof c.kind.Native === "object" &&
      "VirtualList" in c.kind.Native,
  );
  if (list) {
    const [example, ...others] = list.children;
    for (const row of others) {
      row.style = example.style;
      row.children.forEach((cell, i) => {
        cell.style = example.children[i].style;
        cell.children.forEach((child, j) => (child.style = example.children[i].children[j].style));
      });
    }
  }
  return table;
}
const diskIcon = createMemo(() => nativeElement(<Icon name="disk" side={15} color={palette.muted} />));
// Styles are immutable in the SDK. Share these across the dense list.
const pathLabel = nativeElement(
  <Text bold flex>
    {""}
  </Text>,
);
const headerRow = nativeElement(<Row gap={8} size={12} />);
const usageLabel = createMemo(() => nativeElement(<Text color={palette.muted}>{""}</Text>));
const meters = createMemo(() =>
  [palette.info, palette.warning, palette.danger].map((color) => ({
    percent: nativeElement(<Text color={color}>{""}</Text>),
    bar: nativeElement(<Progress value={0} color={color} background={palette.control} radius={4} />),
  })),
);
function label(template: Element, value: string): Element {
  return { ...template, kind: { Text: value } };
}
// Keep one row per mount in the current snapshot. A mode or theme change
// invalidates the readings but can still reuse the path label.
const fileRows: {
  file: Detail["files"][number];
  mode: number;
  theme: ReturnType<typeof getTheme>;
  path: Element;
  header: Element;
  usage: string;
  percent: string;
  level: number;
  view: Element;
}[] = [];

export function mounts(files: Detail["files"]) {
  const i = Number(m.inodes),
    theme = getTheme(),
    pretty = (n: number) =>
      i ? fmt(n) : n < 1073741824 ? fmt(n / 1048576, 1, " MiB") : fmt(n / 1073741824, 1, " GiB");
  fileRows.length = files.length;

  return nativeElement(
    <VirtualList id="mounts" rowHeight={54}>
      {files.map((f, index) => {
        const prev = fileRows[index];
        const samePath = prev?.file.path === f.path;
        if (
          samePath &&
          prev.theme === theme &&
          prev.mode === i &&
          prev.file.device === f.device &&
          Object.is(prev.file.capacity[i], f.capacity[i]) &&
          Object.is(prev.file.used[i], f.used[i])
        )
          return prev.view;
        const path = samePath ? prev.path : label(pathLabel, f.path);
        const cap = f.capacity[i],
          used = f.used[i],
          v = cap > 0 ? Math.min(1, used / cap) : NaN;
        const level = v >= 0.9 ? 2 : v >= 0.75 ? 1 : 0;
        const meter = meters()[level];
        // A counter may change by a few bytes without changing any
        // displayed text. Reuse the header, but keep the exact bar value.
        const usage = pretty(used) + " / " + pretty(cap);
        const percent = fmt(100 * v, 0, "%");
        const header =
          samePath &&
          prev.theme === theme &&
          prev.usage === usage &&
          prev.percent === percent &&
          prev.level === level
            ? prev.header
            : {
                ...headerRow,
                children: [diskIcon(), path, label(usageLabel(), usage), label(meter.percent, percent)],
              };
        const tooltip = f.path + " · " + f.device + " · " + pretty(Math.max(0, cap - used)) + " free";
        const frame =
          prev?.view.style.tooltip === tooltip
            ? prev.view
            : nativeElement(<Column height={54} gap={8} padding={[12, 8]} tooltip={tooltip} />);
        const view: Element = { ...frame, children: [header] };
        if (Number.isFinite(v)) view.children.push({ ...meter.bar, kind: { Native: { Progress: v } } });
        fileRows[index] = { file: f, mode: i, theme, path, header, usage, percent, level, view };
        return view;
      })}
    </VirtualList>,
  );
}
