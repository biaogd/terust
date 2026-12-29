import { node, type Action, type Props } from "./jsx-runtime";
import type { ChartVariant, FieldMode, Plot as PlotData, Native } from "../protocol";
import { palette } from "./theme";
export type { ChartVariant } from "../protocol";
export const Row = (p: Props) => node("Row", p);
export const Column = (p: Props) => node("Column", p);
export const StretchRow = (p: Props) => node("StretchRow", p);
export const Spacer = (p: Props) => Column({ flex: true, ...p });
export const ScrollView = (p: Props & { id: string }) => Column({ flex: true, ...p, scroll: p.id });
type TextContent = string | number;
export const Text = (p: Omit<Props, "children"> & { children?: TextContent | TextContent[] }) =>
  node(
    { Text: Array.isArray(p.children) ? p.children.join("") : String(p.children ?? "") },
    { ...p, children: undefined },
  );
export const Icon = (p: Props & { name: string; side?: number }) =>
  node({ Icon: p.name }, { width: p.side ?? 16, height: p.side ?? 16, ...p });
export const AreaChart = (p: Props & { values: number[] }) => node({ Area: p.values }, p);
export function Sparkline(p: Props & { values: number[]; variant?: Exclude<ChartVariant, "StackedBar"> }) {
  if (p.values.some((v) => !(v >= 0 && v <= 1))) throw Error("Expected sparkline values in [0, 1]");
  return node(
    { Sparkline: { values: p.values, variant: p.variant ?? "Area" } },
    { color: palette.accent, ...p },
  );
}

export type ChartProps = {
  variant?: ChartVariant;
  grid?: 0 | 2 | 4;
  /** Raw axis value in TimeSeriesChart, normalized in Plot. */
  reference?: number;
  showLatest?: boolean;
};
type PlotProps = Props & Omit<PlotData, "colors"> & ChartProps & {
  colors?: number[];
  onSelect?: (sample: number) => unknown;
};
export function Plot(p: PlotProps) {
  const count = p.points[0]?.values.length ?? 1;
  const colors = p.colors ?? [palette.accent, palette.info, palette.warning, palette.purple].slice(0, count);
  const data = { colors, points: p.points, selected: p.selected };
  const { variant, grid, reference, showLatest } = p;
  const select: Action = (e) =>
    "Sample" in e ? p.onSelect?.(e.Sample) : undefined;
  if (variant === undefined && grid === undefined && reference === undefined && showLatest === undefined)
    return node({ Plot: data }, p, select);
  if (reference !== undefined && !(reference >= 0 && reference <= 1))
    throw Error("Expected normalized chart reference in [0, 1]");
  if (grid !== undefined && ![0, 2, 4].includes(grid)) throw Error("Invalid chart grid");
  const bars = variant === "Bar" || variant === "StackedBar";
  if (bars && p.points.some((v, i) => i > 0 && v.x <= p.points[i - 1].x))
    throw Error("Bar samples need distinct positions");
  if (variant === "StackedBar" && p.points.some((v) =>
    v.values.reduce<number>((sum, x) => sum + (x ?? 0), 0) > 1.00001
  )) throw Error("Stacked bar exceeds the chart scale");
  const options = {
    variant: variant ?? "Area",
    grid: grid ?? 4,
    reference: reference ?? null,
    show_latest: showLatest ?? !bars,
  };
  return node({ Chart: { data, options } }, p, select);
}

export type InputProps = Props & {
  id: string;
  value: string;
  placeholder?: string;
  mode?: FieldMode;
  onChange: (value: string) => unknown;
  onSubmit?: (value: string) => unknown;
};
export const Input = (p: InputProps) =>
  node(
    { Input: { mode: p.mode ?? "Line", key: p.id, value: p.value, hint: p.placeholder ?? "", action: [] } },
    p,
    (e) => {
      if ("Change" in e) return p.onChange(e.Change);
      if ("Submit" in e) return p.onSubmit?.(e.Submit);
    },
  );
export const TextArea = (p: InputProps) => Input({ ...p, mode: "Multiline" });
export const NumberInput = (p: InputProps) => Input({ ...p, mode: "Digits" });
export const CodeEditor = (p: InputProps) => TextArea({ ...p, mono: true });
type TerminalProps = Omit<Props, "children" | "onClick" | "onContextMenu" | "copy" | "drag"> & {
  id: number;
  title: string;
  command: string;
  visible?: boolean;
  onClose: (error?: string) => unknown;
};
export const Terminal = ({ id, title, command, visible = true, onClose, ...props }: TerminalProps) =>
  node(
    { Terminal: { id, options: { title, command }, visible, on_close: [] } },
    { flex: true, ...props },
    (e) => {
      if ("TerminalClosed" in e) return onClose("Err" in e.TerminalClosed ? e.TerminalClosed.Err : undefined);
    },
  );

function native(kind: Native, p: Props) {
  return node({ Native: kind }, p);
}
type Identified = Props & { id: string };
export const VirtualList = ({ id, rowHeight, ...props }: Identified & { rowHeight: number }) =>
  native({ VirtualList: { id, row_height: rowHeight } }, { flex: true, ...props });
export const ScrollRow = ({ id, ...props }: Identified) =>
  native({ ScrollRow: { id } }, { flex: true, ...props });
export const Stack = (p: Props) => native("Stack", { flex: true, ...p });
export const SplitPane = ({
  id,
  initial,
  min = 120,
  max = 640,
  ...props
}: Identified & { initial: number; min?: number; max?: number }) =>
  native({ Split: { id, initial, min, max } }, { flex: true, ...props });
export const VerticalSplit = ({
  id,
  initial,
  minTop = 120,
  minBottom = 96,
  ...props
}: Identified & { initial: number; minTop?: number; minBottom?: number }) =>
  native(
    { VerticalSplit: { id, initial, min_top: minTop, min_bottom: minBottom } },
    { flex: true, ...props },
  );
export const Popup = ({ id, context = false, ...props }: Identified & { context?: boolean }) =>
  native({ Popup: { id, context } }, props);
export const TableCell = ({
  table,
  column,
  width,
  header = false,
  ...props
}: Props & { table: string; column: number; width: number; header?: boolean }) =>
  native({ TableCell: { table, column, width, header } }, props);
export const Spinner = (p: Props) => native("Spinner", { width: 16, height: 16, ...p });
export const Progress = ({ value, ...props }: Props & { value: number }) =>
  native({ Progress: value }, { height: 6, ...props });
