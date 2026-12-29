import { batch, createMemo, createSignal } from "solid-js";
import { getTheme, TITLEBAR_HEIGHT, type Context } from "@terust/solid";
import { Monitor } from "./model";
import { appearance, colors, setupTheme, tints } from "./design";
import { type Shot, details } from "./collect";

setupTheme();
// One JS realm per plugin window. Keep the sampler, retention policy and
// theme definitions identical. Publish their changes together at SDK flush.
export const m = new Monitor();
const [epoch, change] = createSignal(0);
const [size, resize] = createSignal({ width: 0, height: 0 });
export const theme = getTheme;
export const mode = appearance;
export function sync(ctx: Context) {
  batch(() => {
    resize(ctx.size());
    change(m.revision);
  });
}

export function read<T>(get: () => T) {
  return createMemo(() => {
    epoch();
    return get();
  });
}
export const shot = read<Shot | undefined>(() => m.shown);
export const sample = () => shot()!;
export const rows = createMemo(() => shot() && details(sample()));
export const resource = read(() => m.resource);
export const metric = read(() => m.metric);
export const core = read(() => m.core);
export const selected = read(() => m.selected);
export const paused = read(() => m.paused);
export const offline = read(() => m.offline);
export const inspect = read(() => m.inspect);
export const message = read(() => m.message());
export const inks = colors;
export const fills = tints;

export const icons = ["chip", "layers", "net", "disk"];
export function channels() {
  const [lime, cyan, violet, amber] = inks();
  return [
    [lime, cyan, violet],
    [cyan, violet],
    [violet, cyan],
    [amber, violet],
  ][resource()];
}
export const layout = createMemo(() => {
  const { width, height: full } = size();
  const height = Math.max(0, full - TITLEBAR_HEIGHT);
  const compact = height < 680,
    gap = compact ? 8 : 12;
  const w = Math.max(740, width - 2 * gap),
    overview = compact ? 64 : 86,
    strip = compact ? 48 : 62;
  const available = height - 30 - 5 * gap - overview;
  const top = Math.max(164, Math.floor(available * 0.58) - strip - 10);
  const lower = Math.max(130, available - top - strip - 10);
  const side = w >= 960 && top >= 206 ? Math.min(380, Math.floor(w * 0.275)) : 0;
  return { width, height, full, gap, w, overview, strip, top, lower, side, plot: side ? w - side - gap : w };
});
export function fmt(n: number, p = 0, unit = "") {
  if (!Number.isFinite(n)) return "—";
  return (
    (n >= 1e6 ? (n / 1e6).toFixed(1) + "M" : n >= 10000 ? (n / 1000).toFixed(1) + "k" : n.toFixed(p)) + unit
  );
}
export function clock(t: number) {
  return [Math.floor(t / 3600) % 24, Math.floor(t / 60) % 60, Math.floor(t) % 60]
    .map((v) => String(v).padStart(2, "0"))
    .join(":");
}
