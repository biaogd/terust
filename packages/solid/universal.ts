import { createRenderer } from "solid-js/universal";
import { createPatchWriter, type Bindings } from "./patch";
import type { Element, Props } from "../ui";
import type { Kind, Patch } from "../protocol";

const SELF = 1,
  STRUCTURE = 2,
  DESCENDANT = 4;
export type Node = {
  tag: string;
  props: Props & { view?: Element; value?: string | number };
  parent?: Node;
  children: Node[];
  dirty: number;
  owner?: Node;
  slots?: Node[];
  links?: Bindings;
  widget?: Element;
  activate?: () => void;
  asWidget?: () => Element;
};

function make(tag: string): Node {
  return { tag, props: {}, children: [], dirty: SELF | STRUCTURE };
}
function mark(n: Node, flags: number) {
  if ((n.dirty & flags) === flags) return;
  n.dirty |= flags;
  for (let p = n.parent; p && !(p.dirty & DESCENDANT); p = p.parent) p.dirty |= DESCENDANT;
}
function detach(parent: Node, node: Node) {
  const index = parent.children.indexOf(node);
  if (index < 0) throw Error("Missing child");
  parent.children.splice(index, 1);
  node.parent = undefined;
  mark(parent, STRUCTURE);
}
function changeText(node: Node, value: string) {
  if (node.props.value === value) return;
  if (node.parent && !!node.props.value !== !!value) mark(node.parent, STRUCTURE);
  node.props.value = value;
  mark(node, SELF);
}
export const {
  render,
  effect,
  memo,
  createComponent,
  createElement,
  createTextNode,
  insertNode,
  insert,
  spread,
  setProp,
  mergeProps,
  use,
} = createRenderer<Node>({
  createElement: make,
  createTextNode(value) {
    const node = make("#text");
    node.props.value = value;
    return node;
  },
  isTextNode: (node) => node.tag === "#text",
  replaceText: changeText,
  setProperty(node, name, value) {
    const old = Reflect.get(node.props, name);
    if (
      old === value ||
      (Array.isArray(value) &&
        Array.isArray(old) &&
        old.length === value.length &&
        value.every((v, i) => v === old[i]))
    )
      return;
    Reflect.set(node.props, name, value);
    mark(node, SELF);
  },
  insertNode(parent, node, anchor) {
    if (node === anchor) return;
    if (node.activate) {
      const activate = node.activate;
      node.activate = undefined;
      activate();
    }
    if (node.parent) detach(node.parent, node);
    const at = anchor ? parent.children.indexOf(anchor) : parent.children.length;
    if (at < 0) throw Error("Missing insertion anchor");
    parent.children.splice(at, 0, node);
    node.parent = parent;
    mark(parent, STRUCTURE);
  },
  removeNode: detach,
  getParentNode: (n) => n.parent,
  getFirstChild: (n) => n.children[0],
  getNextSibling(n) {
    const list = n.parent?.children;
    return list?.[list.indexOf(n) + 1];
  },
});
export { For, Show, Index } from "solid-js";

function kind(n: Node): Kind {
  switch (n.tag) {
    case "row":
      return "Row";
    case "column":
      return "Column";
    case "stretch":
      return "StretchRow";
    case "layers":
      return { Native: "Stack" };
    case "txt":
    case "#text":
      return { Text: String(n.props.value ?? "") };
    default:
      throw Error("Unknown host node: " + n.tag);
  }
}

export function mount(view: () => unknown, sync: () => void = () => {}) {
  const container = make("root");
  const writer = createPatchWriter();
  const dispose = render(view as () => Node, container);

  function drop(n: Node) {
    writer.release(n.links);
    if (n.slots) for (const c of n.slots) if (c.owner === n) drop(c);
    n.links = undefined;
    n.slots = undefined;
    n.owner = undefined;
    n.widget = undefined;
  }
  // Solid can detach, move and reinsert a node several times in a batch.
  // Resolve only final visible slots; empty text anchors never reach GPUI.
  function commit(n: Node, path: number[], out: Patch[]) {
    const fresh = n.owner !== n.parent;
    if (fresh && n.owner) drop(n);
    if (!fresh && !n.dirty) return;
    n.owner = n.parent;
    if (n.tag === "widget") {
      if (!n.props.view) throw Error("Missing widget");
      n.links = writer.widget(out, path, n.props.view, n.widget, n.links);
      n.widget = n.props.view;
    } else {
      let order: Patch["order"] = [];
      const old = n.slots;
      if (fresh || n.dirty & STRUCTURE) {
        const slots = n.children.length
          ? n.children.filter((c) => c.tag !== "#text" || !!c.props.value)
          : empty;
        if (old?.length) {
          const prior = new Map(old.map((c, i) => [c, i]));
          const indices = slots.map((c) => {
            const i = prior.get(c);
            prior.delete(c);
            return i ?? null;
          });
          for (const c of prior.keys()) if (c.owner === n) drop(c);
          if (indices.some((from, i) => from != null && from !== i)) order = indices;
        }
        n.slots = slots;
      }
      const children = n.slots!;
      if (fresh || n.dirty & SELF || order.length || children.length !== old?.length) {
        const props = n.tag === "layers" ? { flex: true, ...n.props } : n.props;
        n.links = writer.node(out, path, kind(n), props, children.length, order, n.links);
      }
      if (fresh || n.dirty & (STRUCTURE | DESCENDANT)) {
        for (let i = 0; i < children.length; i++) {
          const child = children[i];
          if (!child.dirty && child.owner === n) continue;
          path.push(i);
          commit(child, path, out);
          path.pop();
        }
      }
    }
    n.dirty = 0;
  }
  const empty: Node[] = [];
  let root: Node | undefined;
  return {
    dispatch: writer.dispatch,
    dispose() {
      if (root) drop(root);
      writer.finish();
      dispose();
    },
    flush() {
      sync();
      if (container.children.length !== 1) throw Error("Expected a single root");
      const next = container.children[0];
      if (root && next !== root) drop(root);
      root = next;
      const out: Patch[] = [];
      commit(root, [], out);
      writer.finish();
      container.dirty = 0;
      return out;
    },
  };
}
