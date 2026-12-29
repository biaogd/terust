import type { Kind, Style, Event } from "../protocol";

export type Child = Element | number | string | boolean | null | undefined | Child[];
export type Key = string | number;
export type Action = (event: Event) => unknown;
export type Element = {
  key?: Key;
  kind: Kind;
  style: Style;
  children: Element[];
  press?: Action;
  context?: Action;
  action?: Action;
  clipboard?: string;
};
export type Props = {
  key?: Key;
  children?: Child;
  style?: Partial<Style>;
  width?: number;
  height?: number;
  flex?: boolean;
  center?: boolean;
  alignStart?: boolean;
  padding?: number | [number, number];
  gap?: number;
  radius?: number;
  background?: number;
  color?: number;
  hover?: number;
  size?: number;
  wrap?: boolean;
  bold?: boolean;
  mono?: boolean;
  border?: number;
  scroll?: string;
  position?: [number, number];
  drag?: boolean;
  tooltip?: string;
  onClick?: (x: number, y: number) => unknown;
  onContextMenu?: (x: number, y: number) => unknown;
  copy?: string;
};

export function children(value: Child): Element[] {
  const result: Element[] = [];
  function collect(child: Child) {
    if (child == null || typeof child === "boolean") return;
    if (Array.isArray(child)) child.forEach(collect);
    else result.push(typeof child === "object" ? child : node({ Text: String(child) }, {}));
  }
  collect(value);
  return result;
}
export function press(fn: Props["onClick"]): Action | undefined {
  return fn && ((e) => ("Press" in e ? fn(...e.Press) : undefined));
}
export function styleOf(p: Props): Style {
  const pad = p.padding ?? 0;
  return {
    width: p.width ?? null,
    height: p.height ?? null,
    flex: !!p.flex,
    center: !!p.center,
    align_start: !!p.alignStart,
    padding: typeof pad === "number" ? [pad, pad] : pad,
    gap: p.gap ?? 0,
    radius: p.radius ?? 0,
    background: p.background == null ? null : ((p.background << 8) | 255) >>> 0,
    color: p.color ?? null,
    hover: p.hover ?? null,
    size: p.size ?? null,
    wrap: !!p.wrap,
    bold: !!p.bold,
    mono: !!p.mono,
    border: p.border ?? null,
    scroll: p.scroll ?? null,
    position: p.position ?? null,
    drag: !!p.drag,
    tooltip: p.tooltip ?? null,
    ...p.style,
  };
}
export function node(kind: Kind, p: Props, action?: Action): Element {
  return {
    kind,
    style: styleOf(p),
    key: p.key,
    children: children(p.children),
    action,
    press: press(p.onClick),
    context: press(p.onContextMenu),
    clipboard: p.copy,
  };
}
export function jsx<P>(component: (props: P) => Element, props: P, key?: Key): Element {
  const el = component(props);
  return key == null ? el : { ...el, key };
}
export const jsxs = jsx;
export const jsxDEV = jsx;
export function Fragment(p: Props) {
  return node("Column", p);
}
export namespace JSX {
  export type Element = import("./jsx-runtime").Element;
  export interface ElementChildrenAttribute {
    children: unknown;
  }
  export interface IntrinsicAttributes {
    key?: Key;
  }
  export interface IntrinsicElements {}
}
