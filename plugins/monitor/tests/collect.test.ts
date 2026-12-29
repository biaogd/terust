import { expect, test } from "bun:test";
import { sample, pack, details, type Previous } from "../src/collect";
import scenario from "./loopback.json";
import { commands } from "../plugin.toml";

const [a, b] = scenario.responses.map((r) => r[1]);
function parse(input: string, previous?: Previous) {
  return sample(input, previous, previous ? 2 : 1);
}
test("replay runs the declared sampling command", () => {
  for (const [cmd] of scenario.responses) expect(commands.reuse).toEqual([cmd]);
});
test("a single refresh returns the complete bounded filesystem snapshot", () => {
  const extra = Array.from({ length: 64 }, (_, i) => `/dev/vdb${i} 4096 1024 100 30 /data/${i}\n`).join("");
  const { shot } = sample(b + extra, parse(a).previous, 2);
  const { files } = details(shot);
  expect(shot.id).toBe(2);
  expect(files.length).toBe(64);
  expect(files[63].path).toBe("/data/62");
  expect(shot.notice).toContain("Partial process or filesystem list");
});
test("CPU, memory, network, disk, PSI and process deltas", () => {
  const first = parse(a);
  expect(first.shot.values[0]).toBeNaN();
  expect(first.shot.values[3]).toBe(50);
  const s = parse(b, first.previous).shot;
  const at = (i: number, j: number, k = 0) => s.values[12 + i * 18 + j * 3 + k];
  expect(s.values[1]).toBe(at(0, 2, 1));
  expect([0, 3, 6, 7, 9, 10, 84].map((i) => s.values[i])).toEqual([40, 75, 2, 1, 2, 1, 40]);
  expect([at(0, 3), at(0, 5), at(1, 3), at(1, 3, 1), at(2, 1), at(2, 3), at(2, 3, 1), at(2, 4)]).toEqual([
    5, 600, 1, 2, 1, 76, 51, 2,
  ]);
  expect([at(3, 1), at(3, 1, 1), at(3, 2), at(3, 3), at(3, 5)]).toEqual([2.5, 6, 0.325, 25, 2.2]);
  const rows = details(s);
  expect(rows.procs[0].cpu).toBe(24);
  expect(rows.procs[0].read).toBe(0.5);
  expect(rows.procs[1].read).toBeNaN();
  expect(details({ ...s, detail: pack(rows) })).toEqual(rows);
});
test("missing sources, counter reset and PID reuse", () => {
  const s = parse(
    b.replace("P 1500", "P 1600").replace("4195304 ", "0 ").replaceAll("pressure/io", "missing"),
    parse(a).previous,
  ).shot;
  expect(s.values[6]).toBeNaN();
  expect(s.values[81]).toBeNaN();
  expect(details(s).procs.find((p) => p.pid === 5824)?.cpu).toBeNaN();
  expect(() => parse("permission denied")).toThrow("No valid host sample");
});
test("bounded process selection preserves the largest remaining RSS", () => {
  const extra = Array.from(
    { length: 1198 },
    (_, i) => "P 314 11 0 - - " + (10000 + i) + " sample 10 S " + (i === 101 ? 900000 : 4) + " test\n",
  ).join("");
  const first = parse(a + extra);
  const rows = details(parse(b + extra.replaceAll("314 11", "314 12"), first.previous).shot).procs;
  expect(rows.length).toBe(24);
  expect(rows[0].pid).toBe(5824);
  expect(rows.some((v) => v.pid === 10101)).toBe(true);
});
