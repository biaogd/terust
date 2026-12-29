import { createSignal, createMemo, batch } from "solid-js";
import { host, createJsonViewer } from "@terust/solid";
import {
  type Page,
  type Detail,
  type Item,
  type Operation,
  type Shell,
  type Stats,
  command,
  dockerCommand,
  list,
  socketDenied,
  validID,
  RowStream,
  name,
  running,
  startable,
  LogBuffer,
  displayLines,
  sampled,
} from "./docker";

type Job = "list" | "stats" | "Logs" | "Inspect" | "control";
type Tab = { id: number; title: string; command: string };
// Keep each accessor and its Solid setter together on the session model.
function field<T>(initial: T) {
  const [read, set] = createSignal(initial);
  return Object.assign(read, { set });
}

export class Manager {
  page = field<Page>("Containers");
  items = field<Item[]>([]);
  live = createMemo(
    () =>
      new Set(
        this.items()
          .filter(running)
          .map((row) => row.ID),
      ),
  );
  query = field("");
  filter = field(0);
  reverse = field(false);
  offset = field(0);
  selected = field("");
  detail = field<Detail>("Overview");
  output = field<string[]>([]);
  metadata = field<unknown>(undefined);
  viewer = createJsonViewer();
  private clearOutput() {
    this.output.set([]);
    this.metadata.set(undefined);
    this.viewer.reset();
  }
  pending = field<Job | null>(null);
  private access = field<"docker" | "sudo" | null>(null);
  sudo = createMemo(() => this.access() === "sudo");
  error = field("");
  stats = field(new Map<string, Stats>());
  tabs = field<Tab[]>([]);
  active = field(0);
  collapsed = field(false);
  private serial = 0;
  private task?: { cancel(): void };
  private offline = false;

  current = createMemo(() =>
    this.page() === "Containers" ? this.items().find((row) => row.ID === this.selected()) : undefined,
  );
  visible = createMemo(() => {
    const query = this.query().toLowerCase(),
      filter = this.filter();
    const data = this.items().filter(
      (item) =>
        (!filter || running(item) === (filter === 1)) &&
        (!query || Object.values(item).some((s) => s.toLowerCase().includes(query))),
    );
    data.sort((a, b) => (name(a) < name(b) ? -1 : name(a) > name(b) ? 1 : 0));
    return this.reverse() ? data.reverse() : data;
  });

  private stop() {
    const task = this.task;
    this.task = undefined;
    this.pending.set(null);
    task?.cancel();
  }
  disconnect() {
    this.offline = true;
    this.stop();
    this.tabs.set([]);
    this.items.set([]);
    this.stats.set(new Map());
    this.clearOutput();
  }
  // Listing and lifecycle commands must settle. Read-only details and
  // statistics may be superseded without affecting an active shell.
  private ready() {
    if (this.offline || this.pending() === "control" || this.pending() === "list") return false;
    this.stop();
    this.error.set("");
    return true;
  }
  private resetDetail() {
    if (this.pending() === "Logs" || this.pending() === "Inspect") this.stop();
    this.detail.set("Overview");
    this.clearOutput();
  }
  private reconcile() {
    this.offset.set(0);
    const data = this.visible();
    if (this.page() === "Containers" && !data.some((row) => row.ID === this.selected())) {
      this.resetDetail();
      this.selected.set(data[0]?.ID ?? "");
    }
  }
  search(value: string) {
    this.query.set(value.slice(0, 256));
    this.reconcile();
  }
  setFilter(index: number) {
    this.filter.set(index);
    this.reconcile();
  }
  select(id: string) {
    if (id && (!validID(id) || this.page() !== "Containers" || !this.items().some((row) => row.ID === id)))
      return;
    this.resetDetail();
    if (this.pending() === "stats") this.stop();
    this.selected.set(id);
  }

  async navigate(page: Page) {
    if (!this.ready()) return;
    this.page.set(page);
    this.items.set([]);
    this.selected.set("");
    this.offset.set(0);
    this.query.set("");
    this.filter.set(0);
    await this.refresh();
  }
  async refresh() {
    if (!this.ready()) return;
    this.resetDetail();
    await this.request("list", list[this.page()]);
  }
  async sample() {
    if (this.pending() || this.page() !== "Containers" || !this.items().some(running) || !this.ready())
      return;
    await this.request("stats", list.stats);
  }
  async show(detail: Detail, id: string) {
    if (!this.target(id) || !this.ready()) return;
    this.detail.set(detail);
    this.clearOutput();
    if (detail !== "Overview") await this.request(detail, command(detail, id));
  }
  private target(id: string) {
    const item = this.current();
    return item && item.ID === id && validID(id) ? item : undefined;
  }
  async control(op: Operation, id: string) {
    const row = this.target(id);
    if (!row || !(op === "Start" ? startable(row) : running(row)) || !this.ready()) return;
    this.resetDetail();
    await this.request("control", command(op, id));
  }

  private async request(kind: Job, plain: string, sudo = this.sudo()): Promise<void> {
    const cmd = dockerCommand(plain, sudo);
    this.pending.set(kind);
    const stream = new LogBuffer();
    // Fold each SSH chunk into a private snapshot. Processing hundreds of
    // samples during Exit would compete with rendering in the same event.
    const samples = kind === "stats" ? new Map(this.stats()) : undefined;
    const records = samples
      ? new RowStream(false, (item) => {
          if (this.live().has(item.ID)) samples.set(item.ID, sampled(samples.get(item.ID), item));
        })
      : kind === "list"
        ? new RowStream(this.page() === "Containers")
        : undefined;
    const task = records
      ? host.ssh.stream(cmd, (chunk) => records.append(chunk))
      : kind === "Logs"
        ? host.ssh.stream(cmd, ({ data }) => {
            if (this.task === task) this.output.set(stream.append(data));
          })
        : host.ssh.exec(cmd);
    this.task = task;
    let followUp: "refresh" | "sample" | undefined;
    try {
      const { code, stdout, stderr } = await task;
      if (this.task !== task) return;
      if (code) {
        const diagnostic = records?.diagnostic || host.decodeText(stderr);
        // Pin access after the first successful list. Never replay a mutation
        // or silently switch the engine beneath an existing selection.
        if (kind === "list" && !this.access() && !sudo && socketDenied(diagnostic))
          return this.request("list", plain, true);
        const reason =
          (diagnostic || host.decodeText(stdout)).split("\n")[0] || this.output()[0] || "Check Docker access";
        if (sudo && /sudo:.*(?:password|terminal|tty)/i.test(diagnostic))
          throw Error("Docker requires non-interactive sudo access. Check sudo -n docker ps on this host.");
        throw Error("Docker exited " + code + " · " + reason.slice(0, 250));
      }
      const data = host.decodeText(stdout);
      const snapshot = records?.finish() ?? [];
      switch (kind) {
        case "control":
          followUp = "refresh";
          break;
        case "Logs":
          if (data) this.output.set(displayLines(data));
          break;
        case "Inspect": {
          let json;
          try {
            json = JSON.parse(data);
          } catch {
            throw Error("Invalid inspect response");
          }
          this.metadata.set(json);
          break;
        }
        case "list": {
          batch(() => {
            this.access.set(sudo ? "sudo" : "docker");
            const containers = this.page() === "Containers";
            const next = snapshot;
            this.items.set(next);
            this.reconcile();
            if (containers) {
              const live = this.live();
              this.stats.set(new Map([...this.stats()].filter(([id]) => live.has(id))));
              if (live.size) followUp = "sample";
            }
          });
          break;
        }
        case "stats":
          this.stats.set(samples!);
          break;
      }
    } catch (e) {
      if (this.offline || this.task !== task) return;
      if (kind === "list") {
        this.items.set([]);
        this.selected.set("");
        this.stats.set(new Map());
      }
      this.error.set((e instanceof Error ? e.message : String(e)).slice(0, 320));
    } finally {
      if (this.task === task) {
        this.task = undefined;
        this.pending.set(null);
      }
    }
    if (followUp) await this[followUp]();
  }

  open(shell: Shell, id: string) {
    const row = this.target(id);
    if (!row || !running(row) || !this.ready()) return;
    const label = /^[a-zA-Z0-9._-]{1,48}$/.test(row.Names) ? row.Names : id.slice(0, 12);
    const tab = {
      id: ++this.serial,
      title: label + " · " + shell,
      command: dockerCommand(command(shell, id), this.sudo()),
    };
    this.tabs.set([...this.tabs(), tab]);
    this.activate(tab.id);
  }
  activate(id: number) {
    if (!this.tabs().some((tab) => tab.id === id)) return;
    this.active.set(id);
    this.collapsed.set(false);
  }
  close(id: number, error?: string) {
    const next = this.tabs().slice(),
      i = next.findIndex((tab) => tab.id === id);
    if (i < 0) return;
    next.splice(i, 1);
    this.tabs.set(next);
    if (this.active() === id) this.active.set((next[i] ?? next[i - 1])?.id ?? 0);
    if (error) this.error.set(error);
  }
}
