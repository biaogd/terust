import type { Event, Kind, Patch, Token } from "../protocol";
import { press, styleOf, type Action, type Element, type Props } from "../ui/jsx-runtime";
import { equal, keyed, sameStyle, shape } from "./compare";

// Only interactive nodes and their ancestors need persistent bookkeeping.
// No path, style or rendered tree is retained here.
export type Bindings = {
  terminal?: number;
  action?: Token;
  press?: Token;
  context?: Token;
  children?: (Bindings | undefined)[];
};

export function createPatchWriter() {
  let next = 1;
  const handlers = new Map<number, Action>();
  // A terminal belongs to a session ID even when Solid moves its parent
  // (for example when collapsing a split). Retire tokens after the whole
  // frame, so detach/insert order cannot change the host's on_close token.
  const terminals = new Map<number, Bindings>();
  const removed = new Set<number>();
  function finish() {
    for (const key of removed) {
      bind(undefined, terminals.get(key)?.action);
      terminals.delete(key);
    }
    removed.clear();
  }

  function id(t: Token) {
    return t[0] | (t[1] << 8) | (t[2] << 16) | (t[3] << 24);
  }
  function bind(fn?: Action, old?: Token) {
    if (!fn) {
      if (old) handlers.delete(id(old));
      return;
    }
    const n = old ? id(old) : next++;
    handlers.set(n | 0, fn);
    return old ?? [n & 255, (n >>> 8) & 255, (n >>> 16) & 255, n >>> 24];
  }
  function release(links?: Bindings) {
    if (!links) return;
    if (links.terminal == null) bind(undefined, links.action);
    else if (terminals.get(links.terminal) === links) removed.add(links.terminal);
    bind(undefined, links.press);
    bind(undefined, links.context);
    links.children?.forEach(release);
  }

  // The caller already knows this node changed. Write it directly from props.
  function node(
    out: Patch[],
    path: number[],
    kind: Kind,
    p: Props,
    children: number,
    order: Patch["order"],
    old?: Bindings,
  ): Bindings | undefined {
    const click = bind(press(p.onClick), old?.press);
    const context = bind(press(p.onContextMenu), old?.context);
    out.push({
      path: path.slice(),
      kind,
      style: styleOf(p),
      children,
      order,
      press: click ?? null,
      context: context ?? null,
      clipboard: p.copy ?? null,
    });
    return click || context ? { press: click, context } : undefined;
  }

  // Native controls may return a composite value (e.g. a table). Handle just
  // that changed property, reusing its immutable children and keyed rows.
  function widget(
    out: Patch[],
    path: number[],
    el: Element,
    prev?: Element,
    links?: Bindings,
  ): Bindings | undefined {
    if (el === prev) return links;
    if (prev && (el.key !== prev.key || shape(el) !== shape(prev))) {
      release(links);
      prev = undefined;
      links = undefined;
    }
    const terminal = typeof el.kind === "object" && "Terminal" in el.kind ? el.kind.Terminal.id : undefined;
    const action = bind(el.action, terminal == null ? links?.action : terminals.get(terminal)?.action);
    const click = bind(el.press, links?.press);
    const context = bind(el.context, links?.context);
    const old = prev?.children;
    const items = el.children;
    const moved = old?.some((c, i) => i < items.length && c.key !== items[i].key);
    const keys = moved && keyed(items) ? keyed(old!) : undefined;
    const order = keys ? items.map((c) => keys.get(c.key!) ?? null) : [];
    if (
      !prev ||
      order.length ||
      old!.length !== items.length ||
      links?.action !== action ||
      links?.press !== click ||
      links?.context !== context ||
      el.clipboard !== prev.clipboard ||
      !equal(el.kind, prev.kind) ||
      !sameStyle(el.style, prev.style)
    ) {
      let kind = el.kind,
        onPress = click;
      if (typeof kind === "object" && action) {
        if ("Input" in kind) kind = { Input: { ...kind.Input, action } };
        if ("Terminal" in kind) kind = { Terminal: { ...kind.Terminal, on_close: action } };
        if ("Plot" in kind || "Chart" in kind) onPress = action;
      }
      out.push({
        path: path.slice(),
        kind,
        style: el.style,
        children: items.length,
        order,
        press: onPress ?? null,
        context: context ?? null,
        clipboard: el.clipboard ?? null,
      });
    }
    const prior = links?.children;
    let children: Bindings["children"];
    for (let i = 0; i < items.length; i++) {
      const from = keys ? order[i] : i;
      const previous = from == null ? undefined : old?.[from];
      const retained = from == null ? undefined : prior?.[from];
      if (prior && from != null && retained) prior[from] = undefined;
      let child = retained;
      if (items[i] !== previous) {
        path.push(i);
        child = widget(out, path, items[i], previous, retained);
        path.pop();
      }
      if (child) (children ??= [])[i] = child;
    }
    prior?.forEach(release);
    if (!action && !click && !context && !children) return;
    const result = { terminal, action, press: click, context, children };
    if (terminal != null) {
      removed.delete(terminal);
      terminals.set(terminal, result);
    }
    return result;
  }
  return {
    node,
    widget,
    release,
    finish,
    dispatch(token: Token, event: Event) {
      if (token.length === 4) return handlers.get(id(token))?.(event);
    },
  };
}
