import type { Shot } from "./collect";

// Choose a readable step for the four grid intervals. Keep zero as the
// baseline so a small change in a steady gauge doesn't look like a spike.
export function ceiling(peak: number, percent: boolean) {
  if (!(peak > 0)) return percent ? 10 : 1;
  const target = Math.max(peak * 1.12, percent ? 10 : 0.04);
  if (percent && peak <= 100) return [10, 20, 40, 60, 80, 100].find((v) => v >= target) ?? 100;
  const step = target / 4;
  const base = 10 ** Math.floor(Math.log10(step));
  return 4 * base * ([1, 2, 2.5, 4, 5, 8, 10].find((k) => k * base >= step) ?? 10);
}

export function axisLabel(n: number, percent: boolean) {
  const scale = n >= 1e6 ? 1e6 : n >= 1000 ? 1000 : 1;
  return Number((n / scale).toFixed(3)) + (scale === 1e6 ? "M" : scale === 1000 ? "k" : percent ? "%" : "");
}

export function chartRange(range: number, elapsed: number) {
  // Four distinct one-second intervals at minimum, even during startup.
  return Math.min(range, Math.max(4, elapsed));
}

export function spark(values: number[]) {
  const low = Math.min(...values),
    high = Math.max(...values);
  if (high === low) return values.map(() => (high ? 0.52 : 0.07));
  return values.map((v) => 0.07 + (0.84 * (v - low)) / (high - low));
}

// Each column is one sample, ending at the inspected reading. Core IDs
// may disappear or change position between snapshots (CPU hotplug).
export function coreHistory(history: Shot[], end: Shot, columns: number, cores: number[]) {
  const last = history.indexOf(end);
  let first = last;
  while (first > 0 && last - first + 1 < columns && !history[first].gap) first--;
  return cores.map((core) => {
    const values = Array<number | null>(columns).fill(null);
    for (let i = first; i <= last; i++) {
      const shot = history[i];
      const index = shot.cores.indexOf(core);
      if (index < 0) continue;
      const busy = shot.values[84 + index];
      if (Number.isFinite(busy)) values[columns - 1 - last + i] = Math.max(0, Math.min(1, busy / 100));
    }
    return values;
  });
}
