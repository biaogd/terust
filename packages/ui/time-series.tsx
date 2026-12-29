/** @jsxImportSource @terust/ui */
import { getTheme, palette } from "./theme";
import { Column, Row, Text, Plot, Spacer, type ChartProps } from "./primitives";
import type { Sample } from "../protocol";
import type { Child } from "./jsx-runtime";

export type TimePoint = {
  id: number;
  time: number;
  values: ArrayLike<number | null>;
  gap?: boolean;
  label?: string;
};
export type TimeSeriesOptions<T extends TimePoint = TimePoint> = {
  end: number;
  range: number;
  max?: number | ((peak: number) => number);
  min?: number;
  timestamp?: (sample: T) => number;
  label?: (sample: T, offset: number) => string;
  // Read adjacent channels from a packed array without slicing every sample.
  channels?: { count: number; offset: number | ((sample: T) => number) };
};
export type TimeSeries = {
  points: Sample[];
  end: number;
  range: number;
  min: number;
  max: number;
  count: number;
  average: number;
  peak: number;
};

// Keep application timestamps and raw values outside the normalized Plot ABI.
// Null / non-finite values interrupt a line and never contribute to statistics.
export function timeSeries<T extends TimePoint>(
  data: readonly T[],
  { end, range, min = 0, max, timestamp, label, channels }: TimeSeriesOptions<T>,
): TimeSeries {
  if (!Number.isFinite(end) || !Number.isFinite(range) || range <= 0 || !Number.isFinite(min))
    throw Error("Invalid time series bounds");
  let count = 0,
    sum = 0,
    peak = -Infinity;
  const points: Sample[] = [];
  const base = channels?.offset ?? 0;
  const start = end - range;
  for (const p of data) {
    const t = timestamp ? timestamp(p) : p.time;
    if (!Number.isFinite(t)) throw Error("Invalid timestamp");
    if (t < start || t > end) continue;
    const x = Math.min(1, Math.max(0, 1 - (end - t) / range)),
      prev = points[points.length - 1];
    if (!Number.isSafeInteger(p.id) || p.id < 0 || (prev && (prev.id >= p.id || prev.x > x)))
      throw Error("Expected increasing sample IDs and ordered timestamps");
    const size = channels?.count ?? p.values.length;
    if (
      points.length >= 1024 ||
      !Number.isInteger(size) ||
      size < 1 ||
      size > 4 ||
      (prev && size !== prev.values.length)
    )
      throw Error("Expected up to 1024 samples with 1–4 consistent series");
    const off = typeof base === "number" ? base : base(p);
    const values = [];
    for (let i = 0; i < size; i++) {
      const value = p.values[off + i];
      if (value == null || !Number.isFinite(value)) {
        values.push(null);
        continue;
      }
      count++;
      sum += value;
      if (value > peak) peak = value;
      values.push(value);
    }
    points.push({ id: p.id, x, values, gap: !!p.gap, label: label ? label(p, off) : (p.label ?? "") });
  }
  const upper = typeof max === "function"
    ? max(count ? peak : min)
    : max ?? min + Math.max(1, (peak - min) * 1.08);
  if (!Number.isFinite(upper) || upper <= min) throw Error("Invalid time series scale");
  const scale = 1 / (upper - min);
  for (const p of points) {
    const values = p.values;
    for (let i = 0; i < values.length; i++) {
      const v = values[i];
      if (v != null) {
        const y = (v - min) * scale;
        values[i] = y < 0 ? 0 : y > 1 ? 1 : y;
      }
    }
  }
  return { points, end, range, min, max: upper, count, average: sum / count, peak: count ? peak : NaN };
}

const ticks = [4, 3, 2, 1, 0];
const compactTicks = [4, 2, 0];
export function TimeSeriesChart({
  series,
  colors,
  height,
  selected = null,
  onSelect,
  formatTime = String,
  formatValue = (v) => v.toFixed(1),
  empty = "No data",
  axisWidth = 44,
  variant,
  reference,
  grid,
  showLatest,
}: Omit<ChartProps, "variant"> & {
  variant?: Exclude<ChartProps["variant"], "StackedBar">;
  series: TimeSeries;
  colors?: number[];
  height: number;
  selected?: number | null;
  onSelect?: (id: number) => unknown;
  formatTime?: (timestamp: number) => string;
  formatValue?: (v: number) => string;
  empty?: Child;
  axisWidth?: number;
}) {
  const { min, max, points, end, range, count } = series;
  if (reference !== undefined && !Number.isFinite(reference)) throw Error("Invalid chart reference");
  const guide = reference !== undefined && reference >= min && reference <= max
    ? (reference - min) / (max - min)
    : undefined;
  const compact = grid === 2 || (grid !== 4 && height < 96);
  const extended = variant !== undefined || reference !== undefined || showLatest !== undefined;
  if (colors && points.length && points[0].values.length !== colors.length)
    throw Error("Expected one color per series");
  return (
    <Column gap={5}>
      <Row height={height}>
        <Column width={axisWidth} height={height}>
          {(compact ? compactTicks : ticks).map((i) => [
            i !== 4 && <Spacer />,
            <Text size={getTheme().font.axis} color={palette.muted}>
              {formatValue(min + ((max - min) * i) / 4)}
            </Text>,
          ])}
        </Column>
        {count ? (
          <Plot
            flex
            height={height}
            colors={colors}
            points={points}
            variant={variant}
            reference={guide}
            grid={grid ?? (extended && compact ? 2 : undefined)}
            showLatest={showLatest}
            selected={selected}
            onSelect={onSelect}
          />
        ) : (
          <Column flex height={height} center size={getTheme().font.caption} color={palette.muted}>
            {empty}
          </Column>
        )}
      </Row>
      <Row>
        <Column width={axisWidth} />
        {ticks.map((i) => [
          i !== 4 && <Spacer />,
          <Text size={getTheme().font.axis} color={palette.muted}>
            {formatTime(end - (range * i) / 4)}
          </Text>,
        ])}
      </Row>
    </Column>
  );
}
