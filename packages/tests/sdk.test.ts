import "./client";
import { expect, test } from "bun:test";
import { text, encode } from "../protocol/postcard";
import {
  ssh,
  storage,
  deliver,
  takeRequests,
  clipboard,
  session,
  theme,
  log,
  notify,
  confirm,
} from "../host";
import { Column, Row, Text, Input, Terminal, Plot } from "../ui/primitives";
import { createPatchWriter } from "../solid/patch";
import { renderer } from "./native";
import { layouts, type Patch, type Style } from "../protocol";

test("direct widget patches bind input, terminal and chart events and retire replaced actions", () => {
  const ui = createPatchWriter();
  const events: string[] = [];
  const view = (id: string) =>
    Column({
      children: [
        Input({ id, value: "", onChange: (v) => events.push(id + v) }),
        Terminal({ id: 1, title: "Shell", command: "sh", onClose: () => events.push("closed") }),
        Plot({ points: [], selected: null, variant: "Area", onSelect: (n) => events.push("sample " + n) }),
      ],
    });
  const a = view("a"),
    b = view("b");
  const first: Patch[] = [],
    updates: Patch[] = [];
  const links = ui.widget(first, [], a);
  const current = ui.widget(updates, [], b, a, links);
  expect(updates.map((p) => p.path)).toEqual([[0]]);
  const input = (p: Patch) => {
    if (typeof p.kind !== "object" || !("Input" in p.kind)) throw Error("Expected input");
    return p.kind.Input.action;
  };
  ui.dispatch(input(first[1]), { Change: "old" });
  ui.dispatch(input(updates[0]), { Change: "new" });
  const terminal = first[2].kind;
  if (typeof terminal !== "object" || !("Terminal" in terminal)) throw Error("Expected terminal");
  ui.dispatch(terminal.Terminal.on_close, { TerminalClosed: { Ok: null } });
  ui.dispatch(first[3].press!, { Sample: 12 });
  ui.release(current);
  ui.dispatch(first[3].press!, { Sample: 13 });
  expect(events).toEqual(["bnew", "closed", "sample 12"]);
});

test("each generated style field independently triggers a patch", () => {
  const base = Row({});
  for (const [field] of layouts.Style.slice(1)) {
    const ui = renderer();
    ui.update(base);
    const old = base.style[field as keyof Style];
    const value =
      field === "position" || field === "padding"
        ? [1, 2]
        : field === "scroll" || field === "tooltip"
          ? "demo"
          : typeof old === "boolean"
            ? !old
            : 1;
    const next = { ...base, style: { ...base.style, [field]: value } };
    expect(ui.update(next).map((p) => p.path)).toEqual([[]]);
    expect(ui.update({ ...next, style: { ...next.style } })).toEqual([]);
  }
});

test("Postcard patch and style fast paths preserve field order, zeroes and UTF-8", () => {
  const frame = encode({
    patches: [
      {
        path: [0, 128],
        children: 2,
        order: [null, 0],
        kind: "Row",
        press: [1, 255],
        context: [42],
        clipboard: "a",
        style: {
          width: 0,
          height: null,
          flex: true,
          center: false,
          align_start: true,
          padding: [1, 2],
          gap: 3,
          radius: 4,
          background: 0,
          color: 128,
          hover: null,
          size: 5,
          wrap: false,
          bold: true,
          mono: false,
          border: 3,
          scroll: "x",
          position: [-1, 0],
          drag: true,
          tooltip: "中",
        },
      },
    ],
    requests: [],
    light: null,
  });
  const f32 = (v: number) => {
    const bytes = new DataView(new ArrayBuffer(4));
    bytes.setFloat32(0, v, true);
    return new Uint8Array(bytes.buffer);
  };
  expect(new Uint8Array(frame)).toEqual(
    Uint8Array.of(
      1,
      2,
      0,
      128,
      1,
      2,
      2,
      0,
      1,
      0,
      0,
      1,
      ...f32(0),
      0,
      1,
      0,
      1,
      ...f32(1),
      ...f32(2),
      ...f32(3),
      ...f32(4),
      1,
      0,
      1,
      128,
      1,
      0,
      1,
      ...f32(5),
      0,
      1,
      0,
      1,
      3,
      1,
      1,
      120,
      1,
      ...f32(-1),
      ...f32(0),
      1,
      1,
      3,
      0xe4,
      0xb8,
      0xad,
      1,
      2,
      1,
      255,
      1,
      1,
      42,
      1,
      1,
      97,
      0,
      0,
    ),
  );
});

test("UTF-8 across chunk boundaries and Postcard string length transitions", () => {
  for (const n of [0, 125, 126, 127, 128, 1021, 1022, 1023, 1024, 16383, 16384]) {
    const value = "a".repeat(n) + "🦀中文" + "x".repeat(1300);
    const bytes = new TextEncoder().encode(value);
    expect(text(bytes)).toBe(value);
    const frame = encode({ patches: [], requests: [{ id: 1, op: { Log: value } }], light: null });
    expect(new Uint8Array(frame).slice(-bytes.length - 1, -1)).toEqual(bytes);
    const ascii = encode({ patches: [], requests: [{ id: 1, op: { Log: "b".repeat(n) } }], light: null });
    expect(ascii.byteLength).toBe(n + 5 + (n < 128 ? 1 : n < 16384 ? 2 : 3));
  }
});

test("cached subtrees keep actions until unmounted", () => {
  const ui = renderer();
  let count = 0;
  const row = Row({
    onClick: () => {
      count++;
    },
    children: "cached",
  });
  const view = (s: string) => Column({ children: [row, Text({ children: s })] });
  const initial = ui.update(view("a"));
  const token = initial[1].press!;
  expect(ui.update(view("b")).map((p) => p.path)).toEqual([[1]]);
  ui.dispatch(token, { Press: [0, 0] });
  ui.update(Column({}));
  ui.dispatch(token, { Press: [0, 0] });
  expect(count).toBe(1);
});

test("out of order replies, cancelled tasks, typed host operations", async () => {
  const cancelled = ssh.exec("hostname");
  cancelled.cancel();
  await expect(cancelled).rejects.toThrow("Cancelled");
  const results = Promise.all([
    session(),
    theme(),
    storage.get("k"),
    storage.put("k", "v"),
    storage.delete("k"),
    clipboard.write("x"),
    clipboard.read(),
    log("l"),
    notify("n"),
    confirm("c"),
    ssh.canRepeat("uptime"),
  ]);
  const requests = takeRequests();
  expect(requests.map((r) => r.op)).toEqual([
    "Session",
    "Theme",
    { Get: "k" },
    { Put: ["k", "v"] },
    { Delete: "k" },
    { ClipboardWrite: "x" },
    "ClipboardRead",
    { Log: "l" },
    { Notify: "n" },
    { Confirm: "c" },
    { CanRepeat: "uptime" },
  ]);
  for (const { id, op } of requests.reverse()) {
    const reply =
      op === "Session"
        ? { Session: { username: "me", endpoint: "local" } }
        : op === "Theme"
          ? { Theme: { dark: true } }
          : op === "ClipboardRead"
            ? { Value: "ok" }
            : typeof op === "object" && "Get" in op
              ? { Value: null }
              : typeof op === "object" && ("Confirm" in op || "CanRepeat" in op)
                ? { Confirmed: true }
                : "Done";
    deliver({ Reply: [id, { Ok: reply }] });
  }
  expect(await results).toEqual([
    { username: "me", endpoint: "local" },
    { dark: true },
    null,
    undefined,
    undefined,
    undefined,
    "ok",
    undefined,
    undefined,
    true,
    true,
  ]);
});
