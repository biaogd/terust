import { host } from "@terust/solid";
import { commands } from "../plugin.toml";
import { sample, pack, details, type Previous, type Shot } from "./collect";

type Spec = [title: string, unit: string, series: string[], digits: number];
export const main: Spec[] = [
  ["CPU usage", "%", ["Total", "System"], 1],
  ["Memory usage", "%", ["Used"], 1],
  ["Network throughput", " MiB/s", ["RX", "TX"], 2],
  ["Disk throughput", " MiB/s", ["Read", "Write"], 2],
];
export const detail: Spec[][] = [
  [
    ["Per core", "%", ["Busy"], 1],
    ["Load average", "", ["1m", "5m", "15m"], 2],
    ["User / System", "%", ["User", "System"], 1],
    ["I/O wait / Steal", "%", ["Wait", "Steal"], 1],
    ["Running / Blocked", "", ["Running", "Blocked"], 0],
    ["Context switches", "/s", ["Switches"], 0],
  ],
  [
    ["Available", " GiB", ["Available"], 2],
    ["Cache / Buffers", " GiB", ["Cache", "Buffers"], 2],
    ["Swap used", " GiB", ["Swap"], 2],
    ["Swap in / out", " MiB/s", ["In", "Out"], 2],
    ["Dirty / Writeback", " MiB", ["Dirty", "Writeback"], 1],
    ["Memory PSI · 10s", "%", ["Some", "Full"], 1],
  ],
  [
    ["RX / TX packets", "/s", ["RX", "TX"], 0],
    ["RX / TX drops", "/s", ["RX", "TX"], 1],
    ["RX / TX errors", "/s", ["RX", "TX"], 1],
    ["TCP estab / wait", "", ["Estab", "Time wait"], 0],
    ["TCP retransmits", "/s", ["Retransmits"], 1],
    ["UDP sockets", "", ["UDP"], 0],
  ],
  [
    ["Read / Write IOPS", "/s", ["Read", "Write"], 0],
    ["R / W latency", " ms", ["Read", "Write"], 1],
    ["Queue depth", "", ["Queue"], 2],
    ["Busiest device", "%", ["Busy"], 1],
    ["I/O wait", "%", ["Wait"], 1],
    ["I/O PSI · 10s", "%", ["Some", "Full"], 1],
  ],
];

export function mainValue(s: Shot, i: number) {
  return s.values[3 * i] + (i < 2 ? 0 : s.values[3 * i + 1]);
}

export class Monitor {
  revision = 0;
  private old?: Previous;
  private pending?: { cancel(): void };
  private waiting = false;
  private gap = false;
  private retained = 0;
  history: Shot[] = [];
  paused = false;
  offline = false;
  repeat = false;
  error = "";
  resource = 0;
  metric = -1;
  core = 0;
  page = 0;
  range = 300;
  interval = 2;
  selected: number | null = null;
  anchor?: number;
  query = "";
  sort = { column: "cpu", descending: true };
  inodes = false;
  inspect?: number;
  get latest() {
    return this.history[this.history.length - 1];
  }
  get shown() {
    return this.selected === null ? this.latest : this.history.find((s) => s.id === this.selected)!;
  }
  get end() {
    return this.anchor ?? this.latest.up;
  }
  get spec() {
    return this.metric < 0 ? main[this.resource] : detail[this.resource][this.metric];
  }
  offset(s: Shot) {
    if (this.metric < 0) return this.resource * 3;
    if (!this.resource && !this.metric) {
      const i = s.cores.indexOf(this.core);
      return i < 0 ? -1 : 84 + i;
    }
    return 12 + 18 * this.resource + 3 * this.metric;
  }
  visible() {
    const end = this.end;
    return this.history.filter((s) => s.up <= end && s.up >= end - this.range);
  }
  change() {
    this.revision++;
  }
  private stop() {
    const task = this.pending;
    this.pending = undefined;
    this.waiting = false;
    task?.cancel();
  }
  disconnect() {
    this.stop();
    this.old = undefined;
    this.offline = this.paused = true;
    this.error = "";
    this.change();
  }
  private append(shot: Shot, previous: Previous, warn: boolean) {
    const last = this.latest;
    if (last && last.up >= shot.up) throw Error("Host clock reset. Reopen Monitor.");
    if (warn) shot.notice += " · Some counters unavailable";
    shot.gap = this.gap || !!(last && shot.up - last.up > this.interval * 1.8);
    this.gap = false;
    this.old = previous;
    // Pack cold table rows so the active chart never walks process objects.
    if (last) {
      const prior = this.history[this.history.length - 2];
      if (typeof last.detail !== "string") {
        const packed = pack(last.detail);
        last.detail = prior?.detail === packed ? prior.detail : packed;
      }
      if (last.cores.length === shot.cores.length && last.cores.every((id, i) => id === shot.cores[i]))
        shot.cores = last.cores;
      this.retained += this.cost(last, prior);
    }
    // Reserve space for overlapping PID maps and the mount UI during a
    // refresh. Estimates from the 1,200 PID / 64 mount QuickJS replay.
    const reserve = Math.max(1_150_000, 1024 * previous.pids.size + 19456 * details(shot).files.length);
    while (
      this.history.length &&
      (this.history.length >= 901 || shot.up - this.history[0].up > 900 || this.retained + reserve > 2_800_000)
    ) {
      const first = this.history.shift()!;
      this.retained -= this.cost(first, this.history[0]);
    }
    this.history.push(shot);
  }
  // Count a run of identical packed tables only once. Charge when the
  // first copy enters history and release when the last copy leaves.
  private cost(s: Shot, neighbor?: Shot) {
    return (
      s.values.byteLength +
      16 * s.cores.length +
      560 +
      (typeof s.detail === "string" && s.detail !== neighbor?.detail
        ? s.detail.length * (/[^\x00-\xff]/.test(s.detail) ? 2 : 1)
        : 0)
    );
  }
  async run(delay = false) {
    if (this.pending || this.offline || this.paused || this.selected !== null) return;
    const command = commands.reuse[0];
    let task;
    try {
      if (delay) {
        this.waiting = true;
        task = this.pending = host.sleep(this.interval * 1000);
        await task;
        if (task !== this.pending) return;
        this.waiting = false;
      }
      const exec = host.ssh.exec(command);
      task = this.pending = exec;
      const result = await exec;
      if (task !== this.pending) return;
      if (result.code)
        throw Error(
          "Linux sample exited " +
            result.code +
            " · " +
            host.decodeText(result.stderr).split("\n")[0].slice(0, 150),
        );
      const { shot, previous } = sample(
        host.decodeText(result.stdout),
        this.old,
        (this.latest?.id ?? 0) + 1,
      );
      this.append(shot, previous, result.stderr.length > 0);
      this.error = "";
      if (!this.repeat) {
        const grant = host.ssh.canRepeat(command);
        task = this.pending = grant;
        const allowed = await grant;
        if (task !== this.pending) return;
        this.repeat = allowed;
        this.paused = !allowed;
      }
      this.change();
      this.pending = undefined;
      if (this.repeat) void this.run(true);
    } catch (e) {
      if (task !== this.pending || this.offline) return;
      this.pending = undefined;
      this.waiting = false;
      this.paused = true;
      this.error = String(e instanceof Error ? e.message : e).slice(0, 180);
      this.change();
    }
  }
  cycle() {
    this.interval = this.interval === 1 ? 2 : this.interval === 2 ? 5 : this.interval === 5 ? 10 : 1;
    if (this.waiting) {
      this.stop();
      void this.run(true);
    }
    this.change();
  }
  pick(id: number) {
    const s = this.history.find((v) => v.id === id);
    if (!s) return;
    if (s.up > this.end || s.up < this.end - this.range) this.anchor = s.up;
    this.stop();
    this.selected = id;
    this.change();
  }
  peak() {
    let best = -Infinity,
      id = 0;
    for (const s of this.visible()) {
      const value = this.metric < 0 ? mainValue(s, this.resource) : s.values[this.offset(s)];
      if (value >= best) {
        best = value;
        id = s.id;
      }
    }
    if (id) this.pick(id);
  }
  resume() {
    this.selected = null;
    this.inspect = undefined;
    this.anchor = undefined;
    if (!this.paused && !this.offline) {
      this.gap = true;
      this.old = undefined;
      void this.run();
    }
    this.change();
  }
  toggle() {
    if (this.offline) return;
    if (this.paused && !this.repeat && this.selected === null) {
      this.paused = false;
      this.error = "";
      this.gap = true;
      void this.run();
    } else if (this.paused || this.selected !== null) {
      this.paused = false;
      this.resume();
    } else {
      this.paused = true;
      this.stop();
    }
    this.change();
  }
  escape() {
    if (this.inspect != null) {
      this.inspect = undefined;
      this.change();
    } else if (this.selected !== null) this.resume();
  }
  message() {
    if (this.offline) return "SSH ended · Last snapshot only. Reopen from a connected terminal.";
    if (this.error) return this.error;
    if (this.selected !== null) return "Historical snapshot · Esc to return";
    if (this.paused) return this.repeat ? "Sampling paused" : "Click Sample to take another reading.";
    return this.shown?.notice || "Click a reading to chart it · Click the chart to inspect";
  }
}
