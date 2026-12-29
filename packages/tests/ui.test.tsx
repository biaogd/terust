/** @jsxImportSource @terust/ui */
import "./client";
import { expect, test } from "bun:test";
import {
  CommandBar,
  DataTable,
  PropertyList,
  TerminalTabs,
  Text,
  TimeSeriesChart,
  Plot,
  Sparkline,
  timeSeries,
  palette,
  DARK,
  type Element,
  type TableSort,
} from "../ui";
import { renderer } from "./native";

const press = { Press: [0, 0] as [number, number] };
const text = (el: Element): string =>
  typeof el.kind === "object" && "Text" in el.kind ? el.kind.Text : el.children.map(text).join("");

test("toolbar sizes the search frame instead of shrinking its flex input", () => {
  let query = "";
  const bar = (
    <CommandBar
      title="Processes"
      search={{ id: "filter", width: 180, value: query, onChange: (q) => (query = q) }}
    />
  );
  const search = bar.children.at(-1)!;
  expect(search.style.width).toBe(180);
  const input = search.children.at(-1)!;
  expect(input.style.width).toBeNull();
  expect(input.style.flex).toBe(true);
  input.action!({ Change: "nginx" });
  expect(query).toBe("nginx");
  const props = (
    <PropertyList
      labelWidth={70}
      items={[
        { label: "port", value: 0 },
        { label: "name", value: "" },
        { label: "active", value: false },
      ]}
    />
  );
  expect(props.children.map(text)).toEqual(["port0", "name—", "activefalse"]);
});

test("table uses the same responsive layout for header and body without mutating cells", () => {
  const cell = (
    <Text flex bold>
      shared
    </Text>
  );
  const table = (width: number) => (
    <DataTable
      id="demo"
      width={width}
      padding={10}
      gap={5}
      rows={["a"]}
      rowKey={(v) => v}
      columns={[
        { id: "name", title: "Name", grow: 2, cell: () => cell },
        { id: "id", title: "ID", width: 60, cell: (v) => v },
        { id: "extra", title: "Extra", hideBelow: 300, cell: () => null },
      ]}
    />
  );
  for (const [w, widths] of [
    [390, [200, 60, 100]],
    [210, [125, 60]],
  ] as const) {
    const [header, body] = table(w).children;
    for (const row of [header, body.children[0]])
      expect(row.children.map((c) => c.style.width)).toEqual(widths);
  }
  expect(cell.style.flex).toBe(true);
  expect(cell.style.width).toBeNull();
});

test("filter, sort, selection and paging preserve identity and dispatch to the current record", () => {
  const rows = [
    { id: "a", n: NaN },
    { id: "b", n: 2 },
    { id: "c", n: 10 },
    { id: "d", n: 10 },
  ];
  let sort: TableSort = { column: "n", descending: true },
    offset = 0,
    clicked = "";
  const table = (query = "") => (
    <DataTable
      id="demo"
      width={360}
      rows={rows}
      rowKey={(r) => r.id}
      query={query}
      searchText={(r) => r.id}
      sort={sort}
      onSort={(s) => (sort = s)}
      selected={new Set(["c", "d"])}
      onRowClick={(r) => (clicked = r.id)}
      pagination={{ offset, pageSize: 2, onChange: (i) => (offset = i) }}
      columns={[{ id: "n", title: "Value", sortBy: (r) => r.n, cell: (r) => r.id }]}
    />
  );
  const first = table(),
    body = first.children[1];
  expect(text(body)).toBe("cd");
  expect(body.children[0].style.background).toBe(((DARK.selected << 8) | 255) >>> 0);
  const r = renderer();
  const token = r.update(first).find((p) => p.path.join() === "1,0")!.press!;
  first.children.at(-1)!.children.at(-1)!.press!(press);
  expect(offset).toBe(2);
  expect(text(table().children[1])).toBe("ba");
  expect(text(table("B"))).toContain("1–1 of 1");
  offset = 0;
  first.children[0].children[0].press!(press);
  expect(sort.descending).toBe(false);
  const next = table();
  expect(text(next.children[1])).toBe("bc");
  r.update(next);
  r.dispatch(token, press);
  expect(clicked).toBe("c");
  expect(rows.map((r) => r.id)).toEqual(["a", "b", "c", "d"]);
});

test("terminal collapse and sibling closure preserve the surviving terminal's close token", () => {
  const tabs = [1, 2].map((id) => ({ id, title: "tab " + id, command: "/bin/sh" }));
  const closed: unknown[] = [];
  const render = (collapsed: boolean) => (
    <TerminalTabs
      id="tabs"
      tabs={tabs}
      active={2}
      collapsed={collapsed}
      onSelect={() => {}}
      onClose={(id, error) => closed.push([id, error])}
    />
  );
  const ui = renderer();
  const terminal = ui.update(render(false)).find((p) => p.path.join() === "2")!.kind;
  if (typeof terminal === "string" || !("Terminal" in terminal)) throw Error("terminal missing");
  const token = terminal.Terminal.on_close;
  const hidden = render(true);
  expect(hidden.children[2].kind).toMatchObject({ Terminal: { visible: false } });
  ui.update(hidden);
  tabs.shift();
  ui.update(render(false));
  ui.dispatch(token, { TerminalClosed: { Err: "done" } });
  expect(closed).toEqual([[2, "done"]]);
  ui.update(render(false));
  tabs.push(tabs[0]);
  expect(() => render(false)).toThrow("unique");
});

test("native charts retain the old wire format by default and reuse selection callbacks", () => {
  const series = timeSeries([
    { id: 1, time: 0, values: [14] },
    { id: 2, time: 1, values: [18] },
  ], { end: 1, range: 1, min: 10, max: 20 });
  const props = { series, colors: [0x123456], height: 80 };
  const legacy = <TimeSeriesChart {...props} />;
  expect(legacy.children[0].children[1].kind).toHaveProperty("Plot");
  const themed = <TimeSeriesChart series={series} height={100} variant="Bar" />;
  expect(themed.children[0].children[1].kind).toMatchObject({
    Chart: { data: { colors: [palette.accent] }, options: { show_latest: false } },
  });
  const ui = renderer();
  let picked = 0;
  const view = (reference: number) => (
    <TimeSeriesChart {...props} variant="Step" reference={reference} showLatest={false}
      onSelect={(id) => (picked = id)} />
  );
  const initial = ui.update(view(15)).find((p) => p.path.join() === "0,1")!;
  expect(initial.kind).toMatchObject({
    Chart: { options: { variant: "Step", reference: 0.5, grid: 2, show_latest: false } },
  });
  expect(ui.update(view(15))).toHaveLength(0);
  const changes = ui.update(view(30));
  expect(changes).toHaveLength(1);
  expect(changes[0].kind).toMatchObject({ Chart: { options: { reference: null } } });
  ui.dispatch(initial.press!, { Sample: 2 });
  expect(picked).toBe(2);
});

test("charts reject ambiguous bars and invalid values before encoding", () => {
  const point = { id: 1, x: 0.1, values: [0.4], label: "", gap: false };
  const props = { points: [point, { ...point, id: 2 }], colors: [1], selected: null };
  expect(() => <Plot {...props} variant="Bar" />).toThrow("distinct");
  expect(() => <Plot {...props} reference={1.1} />).toThrow("reference");
  expect(() => <Sparkline values={[NaN]} />).toThrow("sparkline");
  expect(<Sparkline variant="Line" values={[0.3, 0.6]} />).toMatchObject({
    kind: { Sparkline: { variant: "Line", values: [0.3, 0.6] } },
  });
});

test("packed channels can use a different time base and position in each snapshot", () => {
  const data = [
    { id: 1, time: 400, up: 2, values: new Float64Array([1, 2, 3]) },
    { id: 2, time: 402, up: 4, values: new Float64Array([4, 5, 6]) },
  ];
  const series = timeSeries(data, {
    end: 4,
    range: 2,
    max: 10,
    timestamp: (p) => p.up,
    channels: { offset: (p) => p.id - 1, count: 2 },
    label: (p, off) => String(p.values[off]),
  });
  expect(series.points.map((p) => p.label)).toEqual(["1", "5"]);
  expect(series.points[1].values[0]).toBeCloseTo(0.5);
  expect(data[1].values[1]).toBe(5);
});

test("time windows preserve gaps and sample IDs, measure raw values and clamp only the plot", () => {
  const samples = [
    { id: 1, time: 0, values: [999, 0] },
    { id: 2, time: 2, values: [-1, NaN] },
    { id: 3, time: 4, values: [1, 4], gap: true, label: "end" },
  ];
  const series = timeSeries(samples, { end: 4, range: 2, min: 0, max: 2 });
  expect(series.points).toEqual([
    { id: 2, x: 0, values: [0, null], gap: false, label: "" },
    { id: 3, x: 1, values: [0.5, 1], gap: true, label: "end" },
  ]);
  expect(series.count).toBe(3);
  expect(series.peak).toBe(4);
  expect(series.average).toBeCloseTo(4 / 3);
  expect(samples[2].values).toEqual([1, 4]);
  let picked = 0;
  const chart = (
    <TimeSeriesChart series={series} colors={[0, 1]} height={100} onSelect={(id) => (picked = id)} />
  );
  chart.children[0].children[1].action!({ Sample: 3 });
  expect(picked).toBe(3);
  expect(() => timeSeries(samples.slice().reverse(), { end: 4, range: 4 })).toThrow("ordered");
  expect(() => timeSeries(samples, { end: 4, range: 0 })).toThrow("bounds");
  expect(() => <TimeSeriesChart series={series} colors={[0]} height={50} />).toThrow("color");
  const missing = timeSeries([{ id: 4, time: 4, values: [null] }], { end: 4, range: 1 });
  expect(text(<TimeSeriesChart series={missing} colors={[0]} height={50} empty="waiting" />)).toContain(
    "waiting",
  );
});
