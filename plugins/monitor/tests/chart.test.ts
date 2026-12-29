import "../../../packages/tests/client";
import { expect, test } from "bun:test";
import { timeSeries } from "@terust/solid";
import { axisLabel, ceiling, chartRange, coreHistory, spark } from "../src/chart";
import { sample } from "../src/collect";
import scenario from "./loopback.json";

test("core heatmaps follow CPU IDs and stop at gaps and the inspected sample", () => {
  const shot = sample(scenario.responses[0][1], undefined, 1).shot;
  const point = (cores: number[], busy: number[], gap = false) => {
    const values = new Float64Array(84 + cores.length);
    values.set(busy, 84);
    return { ...shot, cores, values, gap };
  };
  const selected = point([1, 3], [40, 90]);
  const history = [
    point([1], [60]),
    point([3, 1], [10, 20], true),
    point([3], [NaN]),
    selected,
    point([1], [100]),
  ];
  expect(coreHistory(history, selected, 4, [1, 3])).toEqual([
    [null, 0.2, null, 0.4],
    [null, 0.1, null, 0.9],
  ]);
});

test("short CPU history fills the plot and exposes low readings without changing them", () => {
  const samples = [4.7, 6.8, 5.1].map((cpu, i) => ({ id: i, time: 10 + i * 2, values: [cpu] }));
  const chart = timeSeries(samples, {
    end: 14,
    range: chartRange(300, 4),
    max: (peak) => ceiling(peak, true),
  });
  expect(chart.points.map((p) => p.x)).toEqual([0, 0.5, 1]);
  expect(chart.max).toBe(10);
  expect(chart.points[1].values[0]).toBeCloseTo(0.68);
  expect(chart.peak).toBe(6.8);
  expect(chart.average).toBeCloseTo(16.6 / 3);
  expect(chartRange(60, 95)).toBe(60);
  expect(chartRange(900, 0)).toBe(4);
});

test("multi-series axes include the largest visible channel and distinct fractional ticks", () => {
  const chart = timeSeries(
    [
      { id: 1, time: 0, values: [90, 200] },
      { id: 2, time: 1, values: [0.02, 0.11] },
      { id: 3, time: 2, values: [null, 0.08], gap: true },
    ],
    { end: 2, range: 1, max: (peak) => ceiling(peak, false) },
  );
  expect(chart.max).toBe(0.16);
  expect(chart.points[1].gap).toBe(true);
  expect(chart.points[1].values[0]).toBeNull();
  expect([0, 1, 2, 3, 4].map((i) => axisLabel((chart.max * i) / 4, false))).toEqual([
    "0",
    "0.04",
    "0.08",
    "0.12",
    "0.16",
  ]);
  expect(axisLabel(2.5, true)).toBe("2.5%");
  expect(ceiling(99, true)).toBe(100);
  expect(ceiling(0, false)).toBeGreaterThan(0);
});

test("sparklines preserve order, steady readings and headroom", () => {
  expect(spark([])).toEqual([]);
  expect(spark([0, 0])).toEqual([0.07, 0.07]);
  expect(spark([5, 5])).toEqual([0.52, 0.52]);
  const [first, peak, last] = spark([2, 5, 1]);
  expect(first).toBeGreaterThan(last);
  expect(first).toBeLessThan(peak);
  expect(peak).toBeLessThan(1);
});
