/** @jsxImportSource @terust/ui */
import "./client";
import { expect, test } from "bun:test";
import {
  Button,
  Card,
  Dashboard,
  Drawer,
  Field,
  Form,
  Input,
  JsonViewer,
  TerminalTabs,
  createForm,
  createJsonViewer,
  DARK,
  LIGHT,
  configureTheme,
  getTheme,
  palette,
  setThemeMode,
  type Element,
} from "../ui";
import { createMemo } from "solid-js";
import { renderer } from "./native";
import { syncSystemTheme, systemThemeChanged } from "../ui/theme";

const press = { Press: [0, 0] as [number, number] };
const text = (el: Element): string =>
  typeof el.kind === "object" && "Text" in el.kind ? el.kind.Text : el.children.map(text).join("");

test("form binds input events, validates on submit, then revalidates edits", async () => {
  const saved: string[] = [];
  const f = createForm({
    initial: { name: "", enabled: true },
    validate: (v) => ({ name: v.name.trim() ? undefined : "Required" }),
    onSubmit: (v) => saved.push(v.name),
  });
  const field = () => (
    <Field label="Name" hint="Enter a name" error={f.errors().name}>
      <Input {...f.input("name")} />
    </Field>
  );
  expect(text(field())).toContain("Enter a name");
  expect(await f.submit()).toBe(false);
  expect(text(field())).toContain("Required");
  field().children[1].action!({ Change: "worker" });
  expect(f.dirty()).toBe(true);
  expect(f.errors().name).toBeUndefined();
  expect(await field().children[1].action!({ Submit: "api" })).toBe(true);
  expect(saved).toEqual(["api"]);
  f.reset({ name: "saved", enabled: false });
  f.set("enabled", true);
  f.reset();
  expect(f.dirty()).toBe(false);
  expect(f.values()).toEqual({ name: "saved", enabled: false });
});

test("form prevents duplicate submits and ignores stale failures after reset", async () => {
  let attempts = 0;
  const pending = Promise.withResolvers<void>();
  const f = createForm({
    initial: { name: "api" },
    onSubmit: () => (++attempts === 1 ? pending.promise : Promise.reject(Error("offline"))),
  });
  const first = f.submit();
  expect(await f.submit()).toBe(false);
  expect(attempts).toBe(1);
  const view = () => (
    <Form form={f} resetLabel="Reset">
      <Input {...f.input("name")} />
    </Form>
  );
  expect(text(view())).toContain("Submitting");
  expect(
    view()
      .children.at(-1)!
      .children.every((b) => !b.press),
  ).toBe(true);
  f.reset();
  expect(await f.submit()).toBe(false);
  pending.reject(Error("old"));
  expect(await first).toBe(false);
  expect(text(view())).toContain("offline");
  f.set("name", "web");
  expect(f.failure()).toBe("");
});

test("drawer keeps the underlying view mounted and separates panel and backdrop", () => {
  let closed = 0,
    clicked = 0;
  const view = (open: boolean, side: "left" | "right" = "right") => (
    <Drawer
      open={open}
      id="demo"
      title="Details"
      side={side}
      panel="Info"
      footer="Done"
      onClose={() => closed++}
    >
      <Button onClick={() => clicked++}>Open</Button>
    </Drawer>
  );
  const ui = renderer();
  const token = ui.update(view(false)).find((p) => p.press)!.press!;
  for (const side of ["left", "right"] as const) {
    const v = view(true, side);
    expect(ui.update(v).some((p) => p.path[0] === 0)).toBe(false);
    const overlay = v.children[1],
      panel = overlay.children[side === "right" ? 1 : 0];
    expect(text(panel)).toBe("DetailsInfoDone");
    expect(panel.press).toBeUndefined();
    overlay.children[side === "right" ? 0 : 1].press!(press);
    panel.children[0].children.at(-1)!.press!(press);
    expect(ui.update(view(false)).some((p) => p.path[0] === 0)).toBe(false);
  }
  ui.dispatch(token, press);
  expect(clicked).toBe(1);
  expect(closed).toBe(4);
});

test("dashboard fits spans into rows without mutating shared cards", () => {
  const item = (
    <Card flex key="wide">
      A
    </Card>
  );
  const grid = (width: number, span = 2) => (
    <Dashboard width={width} gap={10} minColumnWidth={100} spans={{ wide: span }} rowHeight={80}>
      {item}
      <Card>B</Card>
      <Card>C</Card>
    </Dashboard>
  );
  const rows = grid(320).children;
  expect(rows.map((r) => r.children.map((c) => c.style.width))).toEqual([[210, 100], [100]]);
  expect(rows[0].style.height).toBe(80);
  expect(grid(209).children.map((r) => r.children[0].style.width)).toEqual([209, 209, 209]);
  expect(item.style.flex).toBe(true);
  expect(item.style.width).toBeNull();
  expect(() => grid(-1)).toThrow();
  expect(() => grid(100, 0)).toThrow();
});

test("JSON tree uses escaped paths, searches collapsed values and preserves expansion", () => {
  const state = createJsonViewer();
  const view = () => (
    <JsonViewer id="details" state={state} value={{ "a/b": { "~": "x".repeat(600) + "Needle" } }} />
  );
  expect(text(view())).not.toContain("Needle");
  view().children[1].children[1].press!(press);
  expect(text(view())).toContain("~");
  view().children[1].children[1].press!(press);
  state.search("needle");
  expect(text(view())).toContain("/a~1b/~0");
  expect(text(view())).toContain("Needle");
  state.search("");
  expect(text(view())).not.toContain("~");
  state.search("missing");
  expect(text(view())).toContain("No matches");
});

test("JSON pages clamp after live updates and bound deep or cyclic data", () => {
  const state = createJsonViewer({ pageSize: 2 });
  const view = (value: unknown) => <JsonViewer id="preview" value={value} state={state} />;
  const items = ["a", "b", "c", "d"];
  view(items).children[2].children.at(-1)!.press!(press);
  expect(text(view(items))).toContain("3–4 / 5");
  expect(text(view(["first"]))).toContain("first");
  state.reset();
  const loop: unknown[] = [];
  loop.push(loop);
  expect(text(view(loop))).toContain("[Circular]");
  expect(text(view(Array(1300).fill(0)))).toContain("Preview limited");
  state.search("nothing");
  expect(text(view(Array.from({ length: 40 }).reduce((x) => [x], {})))).toContain("Preview limited");
  expect(() => createJsonViewer({ pageSize: 65 })).toThrow();
});

test("theme changes invalidate cached styles without replacing a running terminal", async () => {
  const ui = renderer();
  const view = createMemo(() => (
    <Card>
      <TerminalTabs
        id="bar"
        tabs={[{ id: 1, command: "sh", title: "Shell" }]}
        active={1}
        onClose={() => {}}
        onSelect={() => {}}
      />
    </Card>
  ));
  try {
    setThemeMode("system");
    systemThemeChanged(true);
    expect(palette.accent).toBe(DARK.accent);
    ui.update(view());
    const initial = Promise.withResolvers<{ dark: boolean }>();
    const sync = syncSystemTheme(() => initial.promise);
    systemThemeChanged(false);
    initial.resolve({ dark: true });
    await sync;
    expect(palette.accent).toBe(LIGHT.accent);
    expect(view().style.color).toBe(LIGHT.foreground);
    const patches = ui.update(view());
    expect(patches.length).toBeGreaterThan(0);
    expect(patches.some((p) => typeof p.kind === "object" && "Terminal" in p.kind)).toBe(false);
    configureTheme({ light: { accent: 123 }, spacing: { md: 17 }, radius: { lg: 21 }, font: { body: 14 } });
    expect(palette.accent).toBe(123);
    expect(view().style.gap).toBe(17);
    expect(view().style.radius).toBe(21);
    expect(getTheme().font.body).toBe(14);
    setThemeMode("light");
    systemThemeChanged(true);
    expect(getTheme().dark).toBe(false);
    setThemeMode("system");
    expect(getTheme().dark).toBe(true);
  } finally {
    configureTheme({});
    systemThemeChanged(true);
    setThemeMode("system");
  }
});
