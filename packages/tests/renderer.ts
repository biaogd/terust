import { test } from "node:test";
import { deepStrictEqual } from "node:assert";
import { createSignal } from "solid-js";
import { Row, Text, Terminal, type Element } from "../ui";
import type { Event } from "../protocol";
import { createElement, createTextNode, insertNode, insert, mount, setProp } from "../solid/universal";

const click: Event = { Press: [1, 2] };

test("a signal changes one leaf and a flush coalesces writes in path order", () => {
  const [name, setName] = createSignal("original");
  const root = createElement("column");
  const row = createElement("row");
  const label = createElement("txt");
  insertNode(root, row);
  insertNode(row, label);
  insertNode(row, createTextNode(""));
  const ui = mount(() => {
    insert(row, name, null);
    return root;
  });
  deepStrictEqual(
    ui.flush().map((p) => p.path),
    [[], [0], [0, 0], [0, 1]],
  );
  setName("one");
  setName("two");
  deepStrictEqual(
    ui.flush().map((p) => [p.path, p.kind]),
    [[[0, 1], { Text: "two" }]],
  );
  setName("three");
  setProp(label, "value", "old");
  setProp(label, "value", "final");
  setProp(root, "gap", 10);
  const frame = ui.flush();
  deepStrictEqual(
    frame.map((p) => p.path),
    [[], [0, 0], [0, 1]],
  );
  deepStrictEqual(frame[1].kind, { Text: "final" });
  deepStrictEqual(ui.flush(), []);
  ui.dispose();
});

test("moves keep tokens and removed handlers cannot fire", () => {
  const root = createElement("row");
  const a = createElement("txt"),
    b = createElement("txt"),
    c = createElement("txt");
  const [items, setItems] = createSignal([a, b]);
  const events: string[] = [];
  for (const [name, node] of [
    ["a", a],
    ["b", b],
    ["c", c],
  ] as const) {
    setProp(node, "value", name);
    setProp(node, "onClick", () => events.push(name));
  }
  const ui = mount(() => {
    insert(root, items);
    return root;
  });
  const [, first, second] = ui.flush();
  setItems([b, c, a]);
  setProp(a, "value", "new a");
  const frame = ui.flush();
  deepStrictEqual(
    frame.map((p) => p.path),
    [[], [1], [2]],
  );
  deepStrictEqual(frame[0].order, [1, null, 0]);
  deepStrictEqual(frame[2].press, first.press);
  ui.dispatch(second.press!, click);
  setItems([c]);
  deepStrictEqual(ui.flush()[0].order, [1]);
  ui.dispatch(first.press!, click);
  ui.dispatch(second.press!, click);
  ui.dispatch(frame[1].press!, click);
  ui.dispose();
  ui.dispatch(frame[1].press!, click);
  deepStrictEqual(events, ["b", "c"]);
});

test("SDK widget rows rebind callbacks without resending identical content", () => {
  const node = createElement("widget");
  const events: string[] = [];
  const row = (id: string, rev: number) =>
    Text({ key: id, children: id, onClick: () => events.push(id + rev) });
  const list = (children: Element[]) => setProp(node, "view", Row({ children }));
  const a = row("a", 1);
  list([a, row("b", 1)]);
  const ui = mount(() => node);
  const [, first, second] = ui.flush();
  list([a, row("b", 2)]);
  deepStrictEqual(ui.flush(), []);
  list([row("b", 3), a]);
  const moved = ui.flush();
  deepStrictEqual(moved.length, 1);
  deepStrictEqual(moved[0].order, [1, 0]);
  ui.dispatch(second.press!, click);
  ui.dispatch(first.press!, click);
  list([a]);
  ui.flush();
  ui.dispatch(second.press!, click);
  deepStrictEqual(events, ["b3", "a1"]);
  ui.dispose();
});

test("reparenting rewrites the moved branch and releases the old binding", () => {
  const root = createElement("column"),
    a = createElement("row"),
    b = createElement("row");
  const child = createElement("txt");
  let calls = 0;
  setProp(child, "onContextMenu", () => ++calls);
  insertNode(root, a);
  insertNode(root, b);
  insertNode(b, child);
  const ui = mount(() => root);
  const old = ui.flush().at(-1)!.context!;
  insertNode(a, child);
  const changed = ui.flush();
  deepStrictEqual(
    changed.map((p) => p.path),
    [[0], [0, 0], [1]],
  );
  ui.dispatch(old, click);
  ui.dispatch(changed[1].context!, click);
  deepStrictEqual(calls, 1);
  ui.dispose();
});

test("a mounted terminal keeps its close token across layouts and retires it on removal", () => {
  const [layout, setLayout] = createSignal(0);
  const closed: number[] = [];
  const ui = mount(() => () => {
    const key = layout();
    const root = createElement(key === 1 ? "row" : "column");
    if (key !== 2) {
      const widget = createElement("widget");
      setProp(
        widget,
        "view",
        Terminal({
          id: 23,
          title: "Shell",
          command: "sh",
          visible: key !== 1,
          onClose: () => closed.push(key),
        }),
      );
      insertNode(root, widget);
    }
    return root;
  });
  const token = () => {
    const kind = ui.flush().at(-1)!.kind;
    if (typeof kind !== "object" || !("Terminal" in kind)) throw Error("Missing terminal");
    return kind.Terminal.on_close;
  };
  const original = token();
  setLayout(1);
  deepStrictEqual(token(), original);
  const close: Event = { TerminalClosed: { Ok: null } };
  ui.dispatch(original, close);
  setLayout(2);
  ui.flush();
  ui.dispatch(original, close);
  deepStrictEqual(closed, [1]);
  setLayout(3);
  const reopened = token();
  deepStrictEqual(reopened.join() === original.join(), false);
  ui.dispose();
});
