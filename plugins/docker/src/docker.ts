import { commands } from "../plugin.toml";
import { host } from "@terust/solid";

export const pages = ["Containers", "Images", "Volumes", "Networks"] as const;
export type Page = (typeof pages)[number];
export type Detail = "Overview" | "Logs" | "Inspect";
export type Operation = "Start" | "Stop" | "Restart";
export type Shell = "sh" | "bash";
export type Item = Record<string, string>;
export type Stats = { cpu: string; memory: string; cpuHistory: number[]; memHistory: number[] };
export const pageSize = 32;

const [Containers, Images, Networks, Volumes, stats, Logs, Inspect] = commands.reuse;
const [sh, bash, Start, Stop, Restart] = commands.click;
export const list = { Containers, Images, Volumes, Networks, stats };
const targeted = { sh, bash, Start, Stop, Restart, Logs, Inspect };

// Only retry a denied connection to the default local daemon. A different
// socket or remote context may point at an entirely different engine under sudo.
export function socketDenied(stderr: string) {
  return stderr.split("\n").some((line) =>
    /permission denied/i.test(line) &&
    /(?:unix:\/\/|dial unix )\/(?:var\/)?run\/docker\.sock(?:$|[\s:])/i.test(line),
  );
}

export function dockerCommand(cmd: string, sudo: boolean) {
  return sudo ? "sudo -n " + cmd : cmd;
}

export function validID(id: string) {
  return id.length === 64 && /^[0-9a-fA-F]+$/.test(id);
}
export function command(action: keyof typeof targeted, id: string) {
  if (!validID(id)) throw Error("Expected a full container ID");
  return targeted[action].replace("{hex}", id);
}
export function name(row: Item) {
  return row.Names || row.Name || row.Repository || row.ID || "";
}
export function running(row: Item) {
  return row.State === "running";
}
export function startable(row: Item) {
  return row.State === "exited" || row.State === "created";
}
export function rowKey(page: Page, row: Item) {
  switch (page) {
    case "Images":
      return row.Repository + ":" + row.Tag + "@" + row.ID;
    case "Volumes":
      return row.Name;
    default:
      return row.ID;
  }
}
export function rows(
  data: string,
  containers = false,
  ids = new Set<string>(),
  records: Item[] = [],
  consume?: (item: Item) => void,
): Item[] {
  for (const line of data.split("\n")) {
    if (!line.trim()) continue;
    let value;
    try {
      value = JSON.parse(line);
    } catch {
      throw Error("Unexpected Docker CLI output");
    }
    if (!value || typeof value !== "object" || Array.isArray(value))
      throw Error("Unexpected Docker CLI output");
    // Keep only strings. In particular, never coerce arbitrary CLI JSON to a command target.
    const item: Item = Object.create(null);
    for (const key of Object.keys(value)) if (typeof value[key] === "string") item[key] = value[key];
    if (containers) {
      if (!item.ID || !validID(item.ID) || !item.Names || ids.has(item.ID))
        throw Error("Expected a unique full container ID and name");
      ids.add(item.ID);
    }
    if (consume) consume(item);
    else records.push(item);
  }
  return records;
}
// Parse newline-delimited JSON as SSH chunks arrive. Publish the snapshot
// only after a successful exit, including a final row without a newline.
export class RowStream {
  private tail = new Uint8Array(0);
  private records: Item[] = [];
  private ids = new Set<string>();
  private failure?: Error;
  diagnostic = "";
  constructor(
    private containers: boolean,
    private consume?: (item: Item) => void,
  ) {}
  append({ data, stderr }: { data: Uint8Array; stderr: boolean }) {
    if (stderr) {
      const remaining = 1024 - this.diagnostic.length;
      if (remaining > 0) this.diagnostic += host.decodeText(data.subarray(0, remaining));
      return;
    }
    if (this.failure) return;
    let bytes = data;
    if (this.tail.length) {
      bytes = new Uint8Array(this.tail.length + data.length);
      bytes.set(this.tail);
      bytes.set(data, this.tail.length);
    }
    const end = bytes.lastIndexOf(10) + 1;
    this.tail = bytes.slice(end);
    if (!end) return;
    try {
      rows(host.decodeText(bytes.subarray(0, end)), this.containers, this.ids, this.records, this.consume);
    } catch (e) {
      this.failure = e instanceof Error ? e : Error(String(e));
    }
  }
  finish() {
    if (this.failure) throw this.failure;
    if (this.tail.length)
      rows(host.decodeText(this.tail), this.containers, this.ids, this.records, this.consume);
    return this.records;
  }
}

function series(old: number[] = [], value?: string) {
  if (!value) return old;
  const cleaned = value.trim().replace(/%$/, "");
  const n = Number(cleaned);
  return cleaned && Number.isFinite(n) ? [...old.slice(-59), Math.max(0, Math.min(1, n / 100))] : old;
}
export function sampled(old: Stats | undefined, row: Item): Stats {
  return {
    cpu: row.CPUPerc || "—",
    memory: row.MemUsage?.split(" / ")[0] || "—",
    cpuHistory: series(old?.cpuHistory, row.CPUPerc),
    memHistory: series(old?.memHistory, row.MemPerc),
  };
}
export function displayLines(text: string) {
  const lines = text.split("\n");
  if (lines.at(-1) === "") lines.pop();
  return lines.slice(-160).map((s) => s.replace(/[\x00-\x1f\x7f-\x9f]/g, "").slice(0, 1024));
}

// Chunk boundaries can split a UTF-8 character or a log line. Re-decode only
// the incomplete tail and bound it even when the process never writes a newline.
export class LogBuffer {
  private complete: string[] = [];
  private tail = new Uint8Array(0);
  private clipped = false;
  append(chunk: Uint8Array) {
    let start = 0;
    do {
      let end = chunk.indexOf(10, start);
      const newline = end >= 0;
      if (!newline) end = chunk.length;
      if (!this.clipped) {
        const size = Math.min(4096, this.tail.length + end - start);
        const bytes = new Uint8Array(size);
        bytes.set(this.tail);
        bytes.set(chunk.subarray(start, start + size - this.tail.length), this.tail.length);
        this.tail = bytes;
        this.clipped = size === 4096;
      }
      if (newline) {
        this.complete.push(this.last());
        if (this.complete.length > 160) this.complete.shift();
        this.tail = new Uint8Array(0);
        this.clipped = false;
      }
      start = end + 1;
    } while (start < chunk.length);
    return this.tail.length ? [...this.complete.slice(-159), this.last()] : this.complete.slice();
  }
  private last() {
    return host
      .decodeText(this.tail)
      .replace(/[\x00-\x1f\x7f-\x9f]/g, "")
      .slice(0, 1024);
  }
}
