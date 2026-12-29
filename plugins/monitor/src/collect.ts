// A missing or reset counter propagates as NaN until the UI turns it into a gap.
const MiB = 1048576;
type Counters = Map<string, number[]>;
type Process = {
  name: string;
  pid: number;
  user: string;
  state: string;
  threads: number;
  rss: number;
  cpu: number;
  read: number;
  write: number;
};
type Volume = { path: string; device: string; capacity: number[]; used: number[] };
type CountersByPid = Map<string, [number, number, number]>;
export type Previous = {
  up: number;
  fields: Record<string, number>;
  cpu: Counters;
  net: Counters;
  disk: Counters;
  pids: CountersByPid;
};
function clean(s: string, max: number) {
  return s.replace(/[\x00-\x1f\x7f-\x9f]/g, "").slice(0, max);
}
const number = (s: string) => {
  const n = Number(s);
  return n >= 0 && n <= 2e19 ? n : NaN;
};
const delta = (x: number, y: number) => (x >= y ? x - y : NaN);
const div = (x: number, y: number) => (y > 0 ? x / y : NaN);
function split(a: number[], b?: number[]) {
  if (!b) return [NaN, NaN, NaN, NaN, NaN];
  const d = a.map((v, i) => delta(v, b[i]));
  const user = d[0] + d[1],
    sys = d[2] + d[5] + d[6],
    total = user + sys + d[3] + d[4] + d[7];
  return [total, (100 * user) / total, (100 * sys) / total, (100 * d[4]) / total, (100 * d[7]) / total];
}
function aggregate(a: Counters, b: Counters | undefined) {
  return (i: number, max = false) => {
    if (!a.size || a.size !== b?.size) return NaN;
    let total = 0;
    for (const [key, values] of a) {
      const prev = b.get(key);
      if (!prev) return NaN;
      const v = delta(values[i], prev[i]);
      total = max ? Math.max(total, v) : total + v;
    }
    return total;
  };
}
export type Detail = { procs: Process[]; files: Volume[] };
export type Shot = {
  id: number;
  time: number;
  up: number;
  os: string;
  total: number;
  swap: number;
  gap: boolean;
  notice: string;
  values: Float64Array;
  cores: number[];
  detail: Detail | string;
};
export function pack(d: Detail) {
  return JSON.stringify([
    d.files.map((f) => [f.path, f.device, f.capacity, f.used]),
    d.procs.map((p) => [p.name, p.pid, p.user, p.state, p.threads, p.rss, p.cpu, p.read, p.write]),
  ]);
}
export function details(s: Shot): Detail {
  if (typeof s.detail !== "string") return s.detail;
  const [mounts, rows] = JSON.parse(s.detail, (_, v) => (v === null ? NaN : v));
  const files = mounts.map(([path, device, capacity, used]: [string, string, number[], number[]]) =>
    ({ path, device, capacity, used }));
  const procs: Process[] = rows.map(
    ([name, pid, user, state, threads, rss, cpu, read, write]: [
      string,
      number,
      string,
      string,
      number,
      number,
      number,
      number,
      number,
    ]) => ({ name, pid, user, state, threads, rss, cpu, read, write }),
  );
  return { files, procs };
}
export function sample(input: string, old: Previous | undefined, id: number) {
  const cpu: Counters = new Map(),
    net: Counters = new Map(),
    disk: Counters = new Map(),
    devices = new Set<string>();
  const pids: CountersByPid = new Map(),
    files: Volume[] = [];
  const fields: Record<string, number> = Object.create(null);
  let page = NaN,
    time = 0,
    up = 0,
    os = "",
    kernel = "",
    limited = false,
    tcp: string[] = [];
  // Keep only a compact counter tuple per PID across samples. Rank after
  // reading the aggregate CPU line, even for reordered proc output.
  const processes: string[] = [];
  for (const line of input.split("\n")) {
    if (!line || line.length > 4096) continue;
    if (line.startsWith("P ")) {
      if (processes.length < 1200) processes.push(line);
      else limited = true;
      continue;
    }
    const v = line.trim().split(/\s+/);
    const [kind, key, a, b, c] = v;
    function counters(target: Counters, name: string, offset: number, length: number) {
      if (v.length < offset + length) return;
      const nums = v.slice(offset, offset + length).map(number);
      if (nums.every(Number.isInteger)) target.set(name, nums);
    }
    switch (kind) {
      case "T":
        time = number(key);
        page = number(a);
        kernel = clean(b ?? "", 60);
        break;
      case "B":
        for (const d of v) if (d.startsWith("/sys/block/")) devices.add(d.slice(11));
        break;
      case "uptime":
        up = number(key);
        break;
      case "loadavg":
        fields.one = number(key);
        fields.five = number(a);
        fields.fifteen = number(b);
        break;
      case "stat":
      case "meminfo":
      case "vmstat":
        if (key?.startsWith("cpu")) counters(cpu, key, 2, 8);
        else if (key) fields[key.replace(/:$/, "")] = number(a);
        break;
      case "net/dev":
        if (key?.endsWith(":") && key !== "lo:") counters(net, key, 2, 16);
        break;
      case "net/snmp":
        if (key === "Tcp:") {
          if (a === "RtoAlgorithm") tcp = v;
          else for (const k of ["CurrEstab", "RetransSegs"]) fields[k] = number(v[tcp.indexOf(k)]);
        }
        break;
      case "net/sockstat":
        for (let i = 2; i < v.length - 1; i += 2) {
          if (key === "TCP:" && v[i] === "tw") fields.tw = number(v[i + 1]);
          if (key === "UDP:" && v[i] === "inuse") fields.udp = number(v[i + 1]);
        }
        break;
      case "pressure/io":
      case "pressure/memory":
        if (a?.startsWith("avg10=")) fields[kind + "/" + key] = number(a.slice(6));
        break;
      case "diskstats":
        if (devices.has(b)) counters(disk, b, 4, 11);
        break;
      case "LIMIT":
        limited = true;
        break;
      default:
        if (line.startsWith("PRETTY_NAME=")) os = clean(line.slice(12).replace(/^"|"$/g, ""), 60);
        else if (number(key) > 0 && v[5]?.startsWith("/")) {
          if (files.length === 64) {
            limited = true;
            break;
          }
          files.push({
            path: clean(v.slice(5).join(" "), 80),
            device: clean(kind, 48),
            capacity: [number(key), number(b)],
            used: [number(a), number(c)],
          });
        }
    }
  }
  if (!(time > 0 && up > 0 && cpu.has("cpu")))
    throw Error("Expected Linux /proc, awk and date. No valid host sample.");
  const dt = up - (old?.up ?? NaN);
  const [ticks, user, sys, wait, steal] = split(cpu.get("cpu")!, old?.cpu.get("cpu"));
  const top: Process[] = [],
    resident: Process[] = [];
  // Bound the hot lists instead of sorting every PID twice. A row displaced
  // from the CPU list is still eligible for the RSS list.
  function insert(list: Process[], p: Process, byCPU: boolean, limit: number) {
    let i = list.length;
    while (i > 0) {
      const a = list[i - 1];
      const cmp =
        (byCPU ? (p.cpu >= 0 ? p.cpu : -1) - (a.cpu >= 0 ? a.cpu : -1) : 0) || p.rss - a.rss || a.pid - p.pid;
      if (cmp <= 0) break;
      i--;
    }
    if (i >= limit) return p;
    list.splice(i, 0, p);
    return list.length > limit ? list.pop() : undefined;
  }
  for (const line of processes) {
    const v = line.includes("  ") || line.includes("\t") ? line.split(/\s+/) : line.split(" ");
    const pid = +v[6],
      threads = +v[8],
      rss = number(v[10]) / 1024;
    const t = number(v[2]) + number(v[3]),
      r = number(v[4]),
      w = number(v[5]);
    if (v.length < 11 || !(pid >= 0 && threads >= 0 && rss >= 0 && t >= 0 && +v[1] >= 0)) continue;
    const key = pid + ":" + v[1],
      prev = old?.pids.get(key);
    pids.set(key, [t, r, w]);
    const other = insert(
      top,
      {
        pid,
        threads,
        rss,
        name: v.length === 12 ? v[11] : v.slice(11).join(" "),
        user: v[7],
        state: v[9],
        cpu: prev ? Math.min(100, div(delta(t, prev[0]) * 100, ticks)) : NaN,
        read: prev ? delta(r, prev[1]) / dt / MiB : NaN,
        write: prev ? delta(w, prev[2]) / dt / MiB : NaN,
      },
      true,
      16,
    );
    if (other) insert(resident, other, false, 8);
  }
  const procs = top.concat(resident);
  for (const p of procs) {
    p.name = clean(p.name, 48);
    p.user = clean(p.user, 32);
    p.state = clean(p.state, 4);
  }
  const cores = [...cpu.keys()]
    .filter((k) => /^cpu\d+$/.test(k))
    .map((k) => +k.slice(3))
    .sort((a, b) => a - b)
    .slice(0, 256);
  // Four primary series plus 24 groups of up to three values each.
  const values = new Float64Array(84 + cores.length).fill(NaN);
  for (let i = 0; i < cores.length; i++) {
    const name = "cpu" + cores[i],
      d = split(cpu.get(name)!, old?.cpu.get(name));
    values[84 + i] = d[1] + d[2];
  }
  const f = fields;
  const rate = (k: string) => (old ? delta(f[k], old.fields[k]) / dt : NaN);
  const network = aggregate(net, old?.net),
    rx = (i: number) => network(i) / dt;
  const d = aggregate(disk, old?.disk),
    io = (i: number) => d(i) / dt;
  const total = f.MemTotal / MiB,
    available = f.MemAvailable / MiB,
    swap = f.SwapTotal / MiB;
  const groups = [
    [user + sys, sys],
    [Math.min(100, Math.max(0, 100 - 100 * div(available, total)))],
    [rx(0) / MiB, rx(8) / MiB],
    [io(2) / 2048, io(6) / 2048],
    [],
    [f.one, f.five, f.fifteen],
    [user, sys],
    [wait, steal],
    [f.procs_running, f.procs_blocked],
    [rate("ctxt")],
    [available],
    [f.Cached / MiB, f.Buffers / MiB],
    [Math.max(0, swap - f.SwapFree / MiB)],
    [(rate("pswpin") * page) / MiB, (rate("pswpout") * page) / MiB],
    [f.Dirty / 1024, f.Writeback / 1024],
    [f["pressure/memory/some"], f["pressure/memory/full"]],
    [rx(1), rx(9)],
    [rx(3), rx(11)],
    [rx(2), rx(10)],
    [f.CurrEstab, f.tw],
    [rate("RetransSegs")],
    [f.udp],
    [io(0), io(4)],
    [div(d(3), d(0)), div(d(7), d(4))],
    [io(10) / 1000],
    [Math.min(100, d(9, true) / dt / 10)],
    [wait],
    [f["pressure/io/some"], f["pressure/io/full"]],
  ];
  groups.forEach((v, i) => values.set(v, i * 3));
  const notice = [
    cpu.size > 257 && "First 256 CPU cores only",
    limited && "Partial process or filesystem list",
    !net.size && "No interfaces",
    !disk.size && "No physical disk counters",
    !files.length && "No filesystem data",
    !procs.length && "No visible processes",
  ]
    .filter(Boolean)
    .join(" · ");
  const shot: Shot = {
    id,
    time,
    up,
    os: os || "Linux " + kernel,
    swap,
    total,
    values,
    cores,
    detail: { procs, files },
    notice,
    gap: false,
  };
  return { shot, previous: { up, fields, cpu, net, disk, pids } };
}
