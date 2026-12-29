import { createMemo, createRenderEffect, getOwner, runWithOwner, type JSX } from "solid-js";
import * as native from "../ui";
import { createElement, insert, setProp, type Node } from "./universal.js";
import { getTheme } from "../ui/theme";

type Slot = JSX.Element | native.Element | Slot[];
type Slots<P> = {
  [K in keyof P]: K extends
    | "children"
    | "summary"
    | "actions"
    | "panel"
    | "footer"
    | "empty"
    | "notice"
    | "label"
    ? native.Element extends P[K]
      ? Slot
      : P[K]
    : P[K];
};
export type Props = Slots<native.Props>;
export type DrawerProps = Slots<native.DrawerProps>;
export type DashboardProps = Slots<native.DashboardProps>;
export type InputProps = Slots<native.InputProps>;
export type Child = Slot;
export type Element = JSX.Element;

// Component values can live in a native slot (a table cell, drawer panel,
// gauge label...) or be inserted into a Solid layout. Only inserted nodes
// need their own Solid effects and patch bindings.
function child(value: unknown): native.Child {
  if (typeof value === "function") return child(value());
  if (Array.isArray(value)) return value.map(child);
  if (value && typeof value === "object" && "asWidget" in value) return (value as Node).asWidget!();
  return value as native.Child;
}
const slotNames = new Set(["children", "summary", "actions", "panel", "footer", "empty", "notice", "label"]);

// Keep the identity of nested components when only their values change.
// Reading the JSX getter on every native rebuild would remount a child
// component (and reset its local signals) on its own button press.
function slotReader<P extends object>(p: Slots<P>) {
  const owner = getOwner();
  let cache: Map<string, () => unknown> | undefined;
  return () => {
    const props: Record<string, unknown> = {};
    for (const key in p) {
      if (!slotNames.has(key)) props[key] = p[key];
      else if (owner === getOwner())
        props[key] = child(p[key]); // immediately materialized list row
      else {
        cache ??= new Map();
        let read = cache.get(key);
        if (!read) {
          read = runWithOwner(owner, () => createMemo(() => p[key]))!;
          cache.set(key, read);
        }
        props[key] = child(read());
      }
    }
    return props as P;
  };
}

function component<P extends object>(props: P, build: () => native.Element, tag = "widget"): JSX.Element {
  const node = createElement(tag);
  node.asWidget = build;
  const owner = getOwner();
  node.activate = () =>
    runWithOwner(owner, () => {
      if (tag === "widget") {
        createRenderEffect(() => {
          getTheme();
          setProp(node, "view", build());
        });
        return;
      }
      const p = props as Record<string, unknown>;
      createRenderEffect(() => {
        for (const key of Object.keys(node.props)) {
          if (key !== "value" && !(key in p)) setProp(node, key, undefined);
        }
        for (const key in p) if (key !== "children") setProp(node, key, p[key]);
        if (tag === "txt") {
          const value = child(p.children);
          setProp(node, "value", Array.isArray(value) ? value.join("") : value);
        }
      });
      if (tag !== "txt" && "children" in p) insert(node, () => p.children);
    });
  return node as unknown as JSX.Element;
}

function wrap<P extends object>(
  fn: (props: P) => native.Element,
  tag?: string,
): (props: Slots<P>) => JSX.Element {
  return (props) => {
    const read = slotReader<P>(props);
    return component(props, () => fn(read()), tag);
  };
}

export const AreaChart = /* @__PURE__ */ wrap(native.AreaChart);
export const Badge = /* @__PURE__ */ wrap(native.Badge);
export const Breadcrumbs = /* @__PURE__ */ wrap(native.Breadcrumbs);
export const Button = /* @__PURE__ */ wrap(native.Button);
export const Caption = /* @__PURE__ */ wrap(native.Caption);
export const Card = /* @__PURE__ */ wrap(native.Card);
export const Checkbox = /* @__PURE__ */ wrap(native.Checkbox);
export const CodeEditor = /* @__PURE__ */ wrap(native.CodeEditor);
export const Column = /* @__PURE__ */ wrap(native.Column, "column");
export const CommandBar = /* @__PURE__ */ wrap(native.CommandBar);
export const Confirm = /* @__PURE__ */ wrap(native.Confirm);
export const Constraints = /* @__PURE__ */ wrap(native.Constraints);
export const Dashboard = /* @__PURE__ */ wrap(native.Dashboard);
export const DatePicker = /* @__PURE__ */ wrap(native.DatePicker);
export const Dialog = /* @__PURE__ */ wrap(native.Dialog);
export const Divider = /* @__PURE__ */ wrap(native.Divider);
export const DonutChart = /* @__PURE__ */ wrap(native.DonutChart);
export const Drawer = /* @__PURE__ */ wrap(native.Drawer);
export const DropdownMenu = /* @__PURE__ */ wrap(native.DropdownMenu);
export const EmptyState = /* @__PURE__ */ wrap(native.EmptyState);
export const Field = /* @__PURE__ */ wrap(native.Field);
export const Form = /* @__PURE__ */ wrap(native.Form);
export const Gauge = /* @__PURE__ */ wrap(native.Gauge);
export const Grid = /* @__PURE__ */ wrap(native.Grid);
export const Heatmap = /* @__PURE__ */ wrap(native.Heatmap);
export const Icon = /* @__PURE__ */ wrap(native.Icon);
export const Input = /* @__PURE__ */ wrap(native.Input);
export const JsonViewer = /* @__PURE__ */ wrap(native.JsonViewer);
export const Loading = /* @__PURE__ */ wrap(native.Loading);
export const LogViewer = /* @__PURE__ */ wrap(native.LogViewer);
export const Menu = /* @__PURE__ */ wrap(native.Menu);
export const Metric = /* @__PURE__ */ wrap(native.Metric);
export const MultiSelect = /* @__PURE__ */ wrap(native.MultiSelect);
export const NumberInput = /* @__PURE__ */ wrap(native.NumberInput);
export const Pagination = /* @__PURE__ */ wrap(native.Pagination);
export const Plot = /* @__PURE__ */ wrap(native.Plot);
export const Popup = /* @__PURE__ */ wrap(native.Popup);
export const Progress = /* @__PURE__ */ wrap(native.Progress);
export const Radio = /* @__PURE__ */ wrap(native.Radio);
export const ResponsiveSplit = /* @__PURE__ */ wrap(native.ResponsiveSplit);
export const Row = /* @__PURE__ */ wrap(native.Row, "row");
export const ScrollRow = /* @__PURE__ */ wrap(native.ScrollRow);
export const ScrollView = /* @__PURE__ */ wrap(native.ScrollView);
export const Search = /* @__PURE__ */ wrap(native.Search);
export const Select = /* @__PURE__ */ wrap(native.Select);
export const SidebarItem = /* @__PURE__ */ wrap(native.SidebarItem);
export const Spacer = /* @__PURE__ */ wrap(native.Spacer);
export const Sparkline = /* @__PURE__ */ wrap(native.Sparkline);
export const Spinner = /* @__PURE__ */ wrap(native.Spinner);
export const SplitPane = /* @__PURE__ */ wrap(native.SplitPane);
export const Stack = /* @__PURE__ */ wrap(native.Stack, "layers");
export const StackedChart = /* @__PURE__ */ wrap(native.StackedChart);
export const StretchRow = /* @__PURE__ */ wrap(native.StretchRow, "stretch");
export const Switch = /* @__PURE__ */ wrap(native.Switch);
export const TableCell = /* @__PURE__ */ wrap(native.TableCell);
export const Tabs = /* @__PURE__ */ wrap(native.Tabs);
export const Terminal = /* @__PURE__ */ wrap(native.Terminal);
export const TerminalTabs = /* @__PURE__ */ wrap(native.TerminalTabs);
export const Text = /* @__PURE__ */ wrap(native.Text, "txt");
export const TextArea = /* @__PURE__ */ wrap(native.TextArea);
export const TimeSeriesChart = /* @__PURE__ */ wrap(native.TimeSeriesChart);
export const Toast = /* @__PURE__ */ wrap(native.Toast);
export const Tooltip = /* @__PURE__ */ wrap(native.Tooltip);
export const TreeItem = /* @__PURE__ */ wrap(native.TreeItem);
export const VerticalSplit = /* @__PURE__ */ wrap(native.VerticalSplit);
export const VirtualList = /* @__PURE__ */ wrap(native.VirtualList);
export const WindowFrame = /* @__PURE__ */ wrap(native.WindowFrame);

// Materialize a single immutable row or style template for reuse in a dense list.
// Call from a tracked expression if the input depends on signals.
export function nativeElement(view: JSX.Element): native.Element {
  const result = child(view);
  if (!result || typeof result !== "object" || Array.isArray(result) || !("kind" in result))
    throw Error("Expected one native component");
  return result;
}

// For optimized SDK subtrees that already own immutable row caches.
export function Native(props: { view: native.Element }): JSX.Element {
  return component(props, () => props.view);
}

export function breakpoint(width: number) {
  getTheme();
  return native.breakpoint(width);
}

type ResponsiveProps = {
  width: number;
  compact: () => JSX.Element;
  regular: () => JSX.Element;
  wide?: () => JSX.Element;
};
export function Responsive(props: ResponsiveProps): JSX.Element {
  return (() => {
    const mode = breakpoint(props.width);
    return (
      mode === "compact" ? props.compact : mode === "wide" && props.wide ? props.wide : props.regular
    )();
  }) as unknown as JSX.Element;
}

export type DataColumn<T> = Omit<native.DataColumn<T>, "cell"> & { cell: (item: T) => Slot };
export type TablePagination = Omit<native.TablePagination, "status"> & { status?: Slot };
export type DataTableProps<T> = Omit<Slots<native.DataTableProps<T>>, "columns" | "pagination"> & {
  columns: readonly DataColumn<T>[];
  pagination?: TablePagination;
};
function cell(value: Slot) {
  const v = child(value);
  if (Array.isArray(v)) return native.Row({ children: v });
  return typeof v === "boolean" ? null : v;
}
export function DataTable<T>(p: DataTableProps<T>): JSX.Element {
  return component(p, () =>
    native.DataTable<T>({
      ...p,
      empty: child(p.empty),
      notice: child(p.notice),
      pagination: p.pagination && { ...p.pagination, status: child(p.pagination.status) },
      columns: p.columns.map((c) => ({ ...c, cell: (item) => cell(c.cell(item)) })),
    }),
  );
}
export type TableColumn<T> = Omit<native.TableColumn<T>, "cell"> & { cell: (item: T) => Slot };
export function Table<T>(
  p: Omit<Slots<Parameters<typeof native.Table<T>>[0]>, "columns"> & { columns: TableColumn<T>[] },
): JSX.Element {
  return component(p, () =>
    native.Table<T>({
      ...p,
      children: child(p.children),
      columns: p.columns.map((c) => ({ ...c, cell: (item) => child(c.cell(item)) })),
    }),
  );
}
export type Property = { label: string; value: Slot };
export type PropertySection = Omit<native.PropertySection, "items"> & { items: readonly Property[] };
const properties = (items: readonly Property[]) =>
  items.map((item) => ({ ...item, value: child(item.value) }));
export function PropertyList(
  p: Omit<Parameters<typeof native.PropertyList>[0], "items"> & { items: readonly Property[] },
): JSX.Element {
  return component(p, () => native.PropertyList({ ...p, items: properties(p.items) }));
}
export function PropertyPanel(
  p: Omit<Parameters<typeof native.PropertyPanel>[0], "sections"> & { sections: readonly PropertySection[] },
): JSX.Element {
  return component(p, () =>
    native.PropertyPanel({ ...p, sections: p.sections.map((s) => ({ ...s, items: properties(s.items) })) }),
  );
}
export type TreeNode = Omit<native.TreeNode, "children" | "trailing"> & {
  children?: readonly TreeNode[];
  trailing?: Slot;
};
export function TreeView(
  p: Omit<Parameters<typeof native.TreeView>[0], "nodes" | "empty" | "onSelect"> & {
    nodes: readonly TreeNode[];
    empty?: Slot;
    onSelect?: (node: TreeNode) => unknown;
  },
): JSX.Element {
  return component(p, () => {
    const originals = new Map<native.Key, TreeNode>();
    function adapt(n: TreeNode, depth: number): native.TreeNode {
      if (depth > 64 || originals.has(n.id)) throw Error("Duplicate tree key or excessive depth");
      originals.set(n.id, n);
      return { ...n, trailing: child(n.trailing), children: n.children?.map((c) => adapt(c, depth + 1)) };
    }
    return native.TreeView({
      ...p,
      empty: child(p.empty),
      nodes: p.nodes.map((n) => adapt(n, 0)),
      onSelect: p.onSelect ? (n) => p.onSelect?.(originals.get(n.id)!) : undefined,
    });
  });
}
