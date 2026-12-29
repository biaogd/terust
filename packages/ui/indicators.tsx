/** @jsxImportSource @terust/ui */
import { node, type Child, type Props } from "./jsx-runtime";
import { getTheme, palette } from "./theme";
import { Column, Plot, Text } from "./primitives";
import type { Sample } from "../protocol";

type Frame = Pick<Props, "width" | "height" | "flex">;
type Ring = Frame & { label?: Child; track?: number };

function swatches(count: number, colors?: number[]) {
  const t = getTheme();
  const result = colors ?? [t.accent, t.info, t.warning, t.purple, t.danger, t.secondary].slice(0, count);
  if (result.length !== count) throw Error("Expected one color per segment");
  return result;
}

function radial(gauge: boolean, values: number[], colors: number[], {
  track = palette.control, height = 132, label, ...frame
}: Ring) {
  const t = getTheme();
  const center = label == null ? undefined : (
    <Column center color={t.foreground} size={t.font.heading} bold>{label}</Column>
  );
  return node({ Native: { Radial: { gauge, values, colors, track } } },
    { ...frame, height, children: center });
}

export function DonutChart({ values, colors, ...props }: Ring & { values: number[]; colors?: number[] }) {
  const total = values.reduce((a, b) => a + b, 0);
  if (!values.length || values.length > 16 || !Number.isFinite(total) || values.some(v => v < 0))
    throw Error("Expected 1–16 nonnegative donut segments");
  return radial(false, values.map(v => total ? v / total : 0), swatches(values.length, colors), props);
}

export function Gauge({ value, min = 0, max = 100, color = palette.accent, ...props }:
  Ring & { value: number; min?: number; max?: number; color?: number }) {
  if (!Number.isFinite(max - min) || !(max > min && value >= min && value <= max))
    throw Error("Invalid gauge range or value");
  return radial(true, [(value - min) / (max - min)], [color], { label: String(value), ...props });
}

export function Heatmap({ columns, values, low = palette.control, high = palette.accent, ...p }:
  Frame & { columns: number; values: (number | null)[]; low?: number; high?: number }) {
  if (!Number.isInteger(columns) || columns < 1 || columns > 128 || values.length > 4096 ||
      values.some(v => v !== null && !(v >= 0 && v <= 1))) throw Error("Invalid heatmap");
  return node({ Native: { Heatmap: { columns, values, low, high } } }, { height: 112, ...p });
}

type Bucket = Pick<Sample, "id" | "values" | "label">;
export function StackedChart({
  rows, max, colors, selected = null, onSelect, height = 132, ...p
}: Frame & {
  rows: readonly Bucket[];
  max?: number;
  colors?: number[];
  selected?: number | null;
  onSelect?: (id: number) => unknown;
}) {
  const count = rows[0]?.values.length ?? 0;
  if (!rows.length) return <Column height={height} center {...p}><Text color={palette.muted}>No data</Text></Column>;
  if (rows.length > 1024 || count < 1 || count > 4) throw Error("Invalid stacked chart dimensions");
  let peak = 0;
  for (const [i, row] of rows.entries()) {
    if (!Number.isSafeInteger(row.id) || row.id < 0 || (i && rows[i - 1].id >= row.id) ||
        row.values.length !== count || row.values.some(v => v !== null && !(v >= 0)))
      throw Error("Invalid stacked chart sample");
    peak = Math.max(peak, row.values.reduce<number>((a, v) => a + (v ?? 0), 0));
  }
  const scale = max ?? (peak || 1);
  if (!Number.isFinite(scale) || scale <= 0 || scale < peak) throw Error("Invalid stacked chart scale");
  const points = rows.map(({ id, values, label }, i) => ({
    id, label, gap: false, x: rows.length === 1 ? 0.5 : i / (rows.length - 1),
    values: values.map(v => v == null ? null : v / scale),
  }));
  return <Plot {...p} height={height} variant="StackedBar" colors={swatches(count, colors)}
    points={points} selected={selected} onSelect={onSelect} />;
}
