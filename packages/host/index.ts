import type { Message, Op, Request, Reply } from "../protocol";
export { text as decodeText } from "../protocol/postcard";

type Chunk = { data: Uint8Array; stderr: boolean };
type Pending = {
  resolve: (value: Reply) => void;
  reject: (e: Error) => void;
  chunk?: (chunk: Chunk) => void;
};
const jobs = new Map<number, Pending>();
let next = 1,
  closed = false,
  queue: Request[] = [];

export function takeRequests() {
  const sent = queue;
  queue = [];
  return sent;
}

export function deliver(event: Message) {
  if (event === "Disconnected") {
    closed = true;
    queue = [];
    for (const job of jobs.values()) job.reject(Error("SSH disconnected"));
    jobs.clear();
  } else if (typeof event !== "string") {
    if ("Chunk" in event) {
      const { id, data, stderr } = event.Chunk;
      jobs.get(id)?.chunk?.({ data, stderr });
    } else if ("Reply" in event) {
      const [id, result] = event.Reply;
      const job = jobs.get(id);
      jobs.delete(id);
      if (!job) return;
      if ("Ok" in result) job.resolve(result.Ok);
      else job.reject(Error(result.Err));
    }
  }
}

export type Task<T> = Promise<T> & { cancel: () => void };
function request<T>(op: Op, read: (reply: Reply) => T, chunk?: Pending["chunk"]): Task<T> {
  const id = next++;
  const result = new Promise<Reply>((resolve, reject) => {
    if (closed) throw Error("SSH disconnected");
    if (jobs.size >= 16 || queue.length >= 16) throw Error("Too many host requests");
    jobs.set(id, { resolve, reject, chunk });
    queue.push({ id, op });
  }).then(read);
  return Object.assign(result, {
    cancel() {
      const job = jobs.get(id);
      if (!job) return;
      const index = queue.findIndex((r) => r.id === id);
      if (index >= 0) queue.splice(index, 1);
      else queue.push({ id, op: "Cancel" });
      jobs.delete(id);
      job.reject(Error("Cancelled"));
    },
  });
}

type Keys<T> = T extends object ? keyof T : never;
function field<K extends Keys<Reply>>(name: K) {
  return (r: Reply) => {
    if (typeof r === "string" || !(name in r)) throw Error("Unexpected reply for " + name);
    return (r as Extract<Reply, Record<K, unknown>>)[name];
  };
}
function done(r: Reply) {
  if (r !== "Done") throw Error("Expected Done");
}
const exit = field("Exit"),
  value = field("Value"),
  confirmed = field("Confirmed");
export const ssh = {
  exec: (command: string) => request({ Exec: { command, stream: false } }, exit),
  stream: (command: string, chunk: NonNullable<Pending["chunk"]>) =>
    request({ Exec: { command, stream: true } }, exit, chunk),
  canRepeat: (command: string) => request({ CanRepeat: command }, confirmed),
};
export const storage = {
  get: (key: string) => request({ Get: key }, value),
  put: (key: string, data: string) => request({ Put: [key, data] }, done),
  delete: (key: string) => request({ Delete: key }, done),
};
export const clipboard = {
  read: () => request("ClipboardRead", value),
  write: (s: string) => request({ ClipboardWrite: s }, done),
};
export const session = () => request("Session", field("Session"));
export const theme = () => request("Theme", field("Theme"));
export const confirm = (s: string) => request({ Confirm: s }, confirmed);
export const notify = (s: string) => request({ Notify: s }, done);
export const log = (s: string) => request({ Log: s }, done);
export const sleep = (ms: number) => request({ After: ms }, done);
export function interval(ms: number, callback: () => unknown) {
  let active = true,
    timer: Task<void> | undefined;
  const schedule = () => {
    if (!active || closed) return;
    timer = sleep(ms);
    timer
      .then(callback, (err) => {
        if (active && !closed) throw err;
      })
      .then(schedule)
      .catch(report);
  };
  schedule();
  return () => {
    active = false;
    timer?.cancel();
  };
}

let failure: unknown;
export function report(e: unknown) {
  failure = e ?? Error("Plugin task failed");
}
export function checkFailure() {
  if (failure !== undefined) throw failure;
}
