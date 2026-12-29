/** @jsxImportSource @terust/ui */
import "./client";
import { expect, test } from "bun:test";
import {
  Button, Column, Constraints, DataTable, DatePicker, DonutChart, DropdownMenu, Gauge, Heatmap,
  MultiSelect, PropertyPanel, Responsive, ResponsiveSplit, StackedChart, Text, TreeView, WindowFrame, TITLEBAR_HEIGHT,
  breakpoint, configureTheme, getTheme, setThemeMode, type Element, type Key,
} from "../ui";

function all(n: Element): Element[] {
  return [n, ...n.children.flatMap(all)];
}
const text = (el: Element): string =>
  typeof el.kind === "object" && "Text" in el.kind ? el.kind.Text : el.children.map(text).join("");
const click = (el: Element, label: string) => {
  const target = all(el).find(n => n.press && (n.style.tooltip === label || text(n).includes(label)));
  if (!target) throw Error("No button " + label);
  target.press!({ Press: [0, 0] });
};

test("window actions occupy one reserved row without styling the body as draggable", () => {
  let count = 0;
  const frame = <WindowFrame actions={<Button onClick={() => count++}>Pause</Button>}><Text>Body</Text></WindowFrame>;
  const [bar, body] = frame.children;
  expect(frame.kind).toBe("Column");
  expect(bar.kind).toBe("Row");
  expect(bar.style.height).toBe(TITLEBAR_HEIGHT);
  expect(bar.style.drag).toBe(false);
  expect(text(body)).toBe("Body");
  click(bar, "Pause");
  expect(count).toBe(1);
});

test("shared density and interaction states follow both theme palettes", () => {
  try {
    expect(() => configureTheme({ breakpoint: { compact: 1200, wide: 900 } })).toThrow();
    expect(() => configureTheme({ row: { sm: NaN } })).toThrow();
    configureTheme({ controlHeight: { sm: 26 }, row: { sm: 25 }, radius: { sm: 6 } });
    for (const mode of ["light", "dark"] as const) {
      setThemeMode(mode);
      const t = getTheme();
      const button = <Button scale="sm" selected>Active</Button>;
      expect(button.style).toMatchObject({ height: 26, size: t.font.caption, color: t.accent, radius: 6 });
      const disabled = <Button onClick={() => {}} onContextMenu={() => {}} disabled>Off</Button>;
      expect(disabled.style.hover).toBeNull();
      expect(disabled.press).toBeUndefined();
      expect(disabled.context).toBeUndefined();
      expect(<Gauge value={40} />).toMatchObject({
        kind: { Native: { Radial: { colors: [t.accent], track: t.control } } },
      });
    }
  } finally {
    setThemeMode("system");
    configureTheme({});
  }
});

test("responsive layout mounts one branch and constrains both axes", () => {
  const fail = (): Element => { throw Error("unused branch"); };
  expect(breakpoint(640)).toBe("regular");
  expect(text(<Responsive width={530} compact={() => <Text>Small</Text>} regular={fail} />)).toBe("Small");
  expect(text(<Responsive width={1200} compact={fail} regular={fail} wide={() => <Text>Wide</Text>} />)).toBe("Wide");
  const split = (width: number) => <ResponsiveSplit width={width} id="panes"><Column /><Column /></ResponsiveSplit>;
  expect(split(610).kind).toMatchObject({ Native: { VerticalSplit: { id: "panes-v" } } });
  expect(split(820).kind).toMatchObject({ Native: { Split: { id: "panes-h" } } });
  expect(() => <Constraints minWidth={400} maxWidth={300} />).toThrow();
  expect(() => <ResponsiveSplit width={610} id="panes"><Column /></ResponsiveSplit>).toThrow();
});

test("native data visualizations preserve gaps and normalize by the combined peak", () => {
  const donut = <DonutChart values={[1, 3]} label="Total" />;
  expect(donut.kind).toMatchObject({ Native: { Radial: { values: [0.25, 0.75], gauge: false } } });
  expect(text(donut)).toBe("Total");
  expect((<Gauge min={10} max={20} value={15} />).kind).toMatchObject({
    Native: { Radial: { values: [0.5], gauge: true } },
  });
  const rows = [{ id: 1, values: [1, 3], label: "A" }, { id: 2, values: [null, 2], label: "B" }];
  let hit = 0;
  const chart = <StackedChart rows={rows} onSelect={id => hit = id} />;
  expect(chart.kind).toMatchObject({
    Chart: { data: { points: [{ values: [0.25, 0.75] }, { values: [null, 0.5] }] }, options: { variant: "StackedBar" } },
  });
  chart.action!({ Sample: 2 });
  expect(hit).toBe(2);
  expect(() => <StackedChart rows={rows} max={3} />).toThrow();
  expect(() => <DonutChart values={[-1, 2]} />).toThrow();
  expect(() => <Heatmap columns={0} values={[]} />).toThrow();
  expect(() => <Heatmap columns={4} values={[NaN]} />).toThrow();
  expect(() => <Gauge value={120} />).toThrow();
});

test("calendar handles leap days, disabled dates and year changes without timezone conversion", () => {
  let month = "2024-02", date = "";
  const picker = () => <DatePicker id="test" month={month} min="2024-02-10" max="2025-01-10"
    onMonthChange={m => month = m} onChange={v => date = v} />;
  expect(() => click(picker(), "Previous month")).toThrow();
  expect(() => click(picker(), "2024-02-09")).toThrow();
  click(picker(), "2024-02-29");
  expect(date).toBe("2024-02-29");
  month = "2024-12";
  click(picker(), "Next month");
  expect(month).toBe("2025-01");
  expect(() => click(picker(), "Next month")).toThrow();
  month = "2100-02";
  expect(all(picker()).some(n => n.style.tooltip === "2100-02-29")).toBe(false);
});

test("disabled options do not dispatch and repeated multi-selection does not mutate the input", () => {
  const items = [{ label: "Web", value: "w" }, { label: "API", value: "a", disabled: true }];
  let keys: string[] = [];
  const original = keys;
  const multi = () => <MultiSelect id="m" value={keys} items={items} onChange={v => keys = v} />;
  expect(() => click(multi(), "API")).toThrow();
  click(multi(), "Web");
  expect(original).toEqual([]);
  expect(keys).toEqual(["w"]);
  click(multi(), "Web");
  expect(keys).toEqual([]);
  const menu = <DropdownMenu id="menu" items={items} label="Pick" onSelect={v => keys = [v]} />;
  click(menu, "Web");
  expect(keys).toEqual(["w"]);
});

test("tree filter exposes ancestor paths while preserving expansion and hidden properties", () => {
  const nodes = [{ id: "svc", label: "Services", children: [{ id: 1, label: "Agent" }] }];
  let expanded = new Set<Key>(), selected: Key | undefined;
  const view = (query = "") => <TreeView id="tree" nodes={nodes} query={query}
    expanded={expanded} onExpand={v => expanded = v} onSelect={v => selected = v.id} />;
  expect(text(view())).not.toContain("Agent");
  expect(text(view("agent"))).toContain("Services");
  expect(expanded.size).toBe(0);
  click(view(), "Services");
  click(view(), "Agent");
  expect(selected).toBe(1);
  const panel = () => <PropertyPanel sections={[{ id: "svc", title: "State", items: [
    { label: "Errors", value: 0 }, { label: "Locked", value: false },
  ] }]} collapsed={expanded} onCollapse={v => expanded = v} />;
  expect(text(panel())).not.toContain("Errors");
  click(panel(), "State");
  expect(text(panel())).toContain("Errors0Lockedfalse");
});

test("select page affects only the filtered and sorted page", () => {
  let keys = new Set<Key>([1]);
  const view = () => <DataTable id="rows" width={400} columns={[{ id: "v", title: "N", cell: v => v, sortBy: v => v }]}
    rows={[1, 2, 3, 4]} rowKey={v => v} selected={keys} onSelectionChange={v => keys = v}
    sort={{ column: "v", descending: true }} query="yes" searchText={v => v === 4 ? "no" : "yes"}
    pagination={{ pageSize: 2, offset: 0, onChange() {} }} />;
  click(view(), "Select page");
  expect([...keys]).toEqual([1, 3, 2]);
  click(view(), "Select row 1");
  expect([...keys]).toEqual([1, 2]);
});
