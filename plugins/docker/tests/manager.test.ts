import "../../../packages/tests/client";
import { expect, test } from "bun:test";
import { Manager } from "../src/manager";
import { rows, command, LogBuffer, sampled, socketDenied, type Stats } from "../src/docker";
import { deliver, takeRequests } from "../../../packages/host";
import { commands } from "../plugin.toml";

const a = "ab".repeat(32),
  b = "12".repeat(32);
const item = (ID: string, Names: string, State = "running") => ({ ID, Names, State, Image: "platform:1" });
const encoder = new TextEncoder();
function reply(id: number, text: string, code = 0, stderr = "") {
  deliver({
    Reply: [id, { Ok: { Exit: { code, stdout: encoder.encode(text), stderr: encoder.encode(stderr) } } }],
  });
}
function chunk(id: number, text: string, stderr = false) {
  deliver({ Chunk: { id, data: encoder.encode(text), stderr } });
}
const task = () => {
  const batch = takeRequests();
  expect(batch).toHaveLength(1);
  return batch[0];
};

test("mutating commands require clicks and a full container ID", () => {
  const click = [
    "docker exec -it {hex} /bin/sh",
    "docker exec -it {hex} /bin/bash",
    "docker start {hex}",
    "docker stop {hex}",
    "docker restart {hex}",
  ];
  const reuse = commands.reuse.slice(0, 7);
  const elevated = (cmd: string) => "sudo -n " + cmd;
  expect(commands.click).toEqual([...click, ...click.map(elevated)]);
  expect(commands.reuse).toEqual([...reuse, ...reuse.map(elevated)]);
  expect(reuse.every((cmd) => /^docker (ps|image ls|network ls|volume ls|stats|logs|inspect) /.test(cmd))).toBe(true);
  for (const id of ["", "abc", "g".repeat(64), a + "\n", a + "; ls"]) {
    expect(() => command("sh", id)).toThrow("full container ID");
    expect(() => rows(JSON.stringify(item(id, "api")), true)).toThrow();
  }
  const row = JSON.stringify(item(a, "api"));
  expect(() => rows(row + "\n" + row, true)).toThrow();
  expect(() => rows("not json")).toThrow();
  expect(command("Stop", a)).toBe("docker stop " + a);
  expect(command("bash", a)).toBe("docker exec -it " + a + " /bin/bash");
});

const denied = "permission denied while trying to connect to the docker API at unix:///var/run/docker.sock";

test("only permission failures on the default daemon socket qualify for sudo", async () => {
  expect(socketDenied("Got permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock: Get ...")).toBe(true);
  expect(socketDenied("dial unix /run/docker.sock: connect: permission denied")).toBe(true);
  for (const error of [
    "Cannot connect to the Docker daemon at unix:///var/run/docker.sock",
    "docker: command not found",
    "permission denied at tcp://example:2376",
    "permission denied at unix:///run/user/1000/docker.sock",
    denied + ".other",
  ]) {
    const m = new Manager();
    const load = m.refresh();
    const req = task();
    chunk(req.id, error, true);
    reply(req.id, "", 1);
    await load;
    expect(m.error()).toContain(error);
    expect(takeRequests()).toEqual([]);
  }
});

async function retryWithSudo(m: Manager) {
  const load = m.refresh();
  const initial = task();
  expect(initial.op).toEqual({ Exec: { command: commands.reuse[0], stream: true } });
  chunk(initial.id, "warning\n" + denied.slice(0, 9), true);
  chunk(initial.id, denied.slice(9), true);
  reply(initial.id, "", 1);
  await Bun.sleep(0);
  const retry = task();
  expect(retry.op).toEqual({ Exec: { command: "sudo -n " + commands.reuse[0], stream: true } });
  expect(m.pending()).toBe("list");
  return { load, id: retry.id };
}

test("sudo is pinned only after a successful list and covers every resource in this window", async () => {
  const m = new Manager();
  const { load, id } = await retryWithSudo(m);
  chunk(id, JSON.stringify(item(a, "api", "exited")));
  reply(id, "");
  await load;
  expect(m.sudo()).toBe(true);
  expect(new Manager().sudo()).toBe(false);
  const inspect = m.show("Inspect", a);
  const req = task();
  expect(req.op).toEqual({ Exec: { command: "sudo -n " + command("Inspect", a), stream: false } });
  reply(req.id, "{}");
  await inspect;
  for (const [i, page] of (["Containers", "Images", "Networks", "Volumes"] as const).entries()) {
    const next = m.navigate(page);
    const list = task();
    expect(list.op).toEqual({ Exec: { command: "sudo -n " + commands.reuse[i], stream: true } });
    reply(list.id, "");
    await next;
  }
});

test("password-required sudo fails once without pinning access or running more commands", async () => {
  const m = new Manager();
  const { load, id } = await retryWithSudo(m);
  chunk(id, "sudo: a password is required", true);
  reply(id, "", 1);
  await load;
  expect(m.pending()).toBe(null);
  expect(m.sudo()).toBe(false);
  expect(m.error()).toContain("non-interactive sudo");
  expect(takeRequests()).toEqual([]);
});

test("never replay a lifecycle command or change daemon after a successful list", async () => {
  const m = new Manager();
  const load = m.refresh();
  const first = task();
  chunk(first.id, JSON.stringify(item(a, "api", "exited")));
  reply(first.id, "");
  await load;
  const start = m.control("Start", a);
  const req = task();
  reply(req.id, "", 1, denied);
  await start;
  expect(takeRequests()).toEqual([]);
  const refresh = m.refresh();
  const again = task();
  chunk(again.id, denied, true);
  reply(again.id, "", 1);
  await refresh;
  expect(takeRequests()).toEqual([]);
  expect(m.sudo()).toBe(false);
});

test("terminals keep their original target through selection, activation and closure", () => {
  const m = new Manager();
  m.items.set([item(a, "api"), item(b, "unsafe; name")]);
  m.select(a);
  m.open("sh", b);
  expect(m.tabs()).toHaveLength(0);
  m.open("sh", a);
  m.select(b);
  m.open("bash", b);
  expect(m.tabs().map((t) => t.command)).toEqual([
    "docker exec -it " + a + " /bin/sh",
    "docker exec -it " + b + " /bin/bash",
  ]);
  expect(m.tabs()[1].title).toBe(b.slice(0, 12) + " · bash");
  m.collapsed.set(true);
  m.activate(1);
  expect(m.collapsed()).toBe(false);
  m.close(1);
  expect(m.active()).toBe(2);
  m.close(2, "Cancelled");
  expect(m.error()).toBe("Cancelled");
  m.items.set([item(a, "api", "paused")]);
  m.select(a);
  m.open("sh", a);
  expect(m.tabs()).toHaveLength(0);
  m.disconnect();
  m.open("bash", a);
  expect(m.tabs()).toHaveLength(0);
});

test("search, filter, sort, and cancellation of stale detail replies", async () => {
  const m = new Manager();
  m.items.set([item(b, "beta", "exited"), item(a, "alpha")]);
  m.search("PLATFORM");
  expect(m.selected()).toBe(a);
  m.reverse.set(true);
  expect(m.visible()[0].ID).toBe(b);
  const logs = m.show("Logs", a);
  const { id, op } = task();
  expect(op).toEqual({
    Exec: { command: "docker logs --timestamps --tail 100 " + a + " 2>&1", stream: true },
  });
  deliver({ Chunk: { id, data: encoder.encode("started\n"), stderr: false } });
  expect(m.output()).toEqual(["started"]);
  m.setFilter(2);
  expect(task()).toEqual({ op: "Cancel", id });
  expect(m.selected()).toBe(b);
  const inspect = m.show("Inspect", b);
  const second = task();
  expect(second.id).not.toBe(id);
  deliver({ Chunk: { id, data: encoder.encode("stale"), stderr: false } });
  reply(id, "stale");
  reply(second.id, '{"Name":"beta"}');
  await Promise.all([logs, inspect]);
  expect(m.metadata()).toEqual({ Name: "beta" });
  expect(m.error()).toBe("");
  m.search("alpha");
  expect(m.selected()).toBe("");
});

test("sampling publishes complete snapshots only after a successful exit", async () => {
  const m = new Manager();
  m.items.set([item(a, "api"), item(b, "worker", "exited")]);
  const data = (ID: string) => JSON.stringify({ ID, CPUPerc: "5%" }) + "\n";
  for (const code of [1, 0]) {
    const pending = m.sample();
    const { id } = task();
    chunk(id, data(a));
    chunk(id, data(b));
    expect(m.stats().size).toBe(0);
    reply(id, "", code);
    await pending;
    expect(m.stats().size).toBe(code ? 0 : 1);
  }
  expect(m.stats().get(a)?.cpuHistory).toEqual([0.05]);
});

test("controls validate state and refresh after success, cancellation does not replay", async () => {
  const m = new Manager();
  m.items.set([item(a, "api", "exited")]);
  m.select(a);
  await m.control("Start", b);
  await m.control("Stop", a);
  expect(takeRequests()).toEqual([]);
  const start = m.control("Start", a);
  const req = task();
  expect(req.op).toEqual({ Exec: { command: "docker start " + a, stream: false } });
  await m.control("Start", a);
  expect(takeRequests()).toEqual([]);
  reply(req.id, a);
  await Bun.sleep(0);
  const list = task();
  expect(list.op).toEqual({ Exec: { command: commands.reuse[0], stream: true } });
  chunk(list.id, JSON.stringify(item(a, "api")));
  reply(list.id, "");
  await Bun.sleep(0);
  const stats = task();
  expect(stats.op).toEqual({ Exec: { command: commands.reuse[4], stream: true } });
  chunk(stats.id, JSON.stringify({ ID: a, CPUPerc: "4.5%", MemUsage: "44 MiB / 2 GiB", MemPerc: "20%" }));
  reply(stats.id, "");
  await start;
  expect(m.stats().get(a)?.memory).toBe("44 MiB");
  const restart = m.control("Restart", a);
  const action = task();
  expect(action.op).toEqual({ Exec: { command: "docker restart " + a, stream: false } });
  deliver({ Reply: [action.id, { Err: "Cancelled" }] });
  await restart;
  expect(m.error()).toBe("Cancelled");
  expect(takeRequests()).toEqual([]);
  const failing = m.refresh();
  const failed = task();
  chunk(failed.id, "permission denied", true);
  reply(failed.id, "", 1);
  await failing;
  expect(m.items()).toEqual([]);
  expect(m.error()).toContain("permission denied");
});

test("list snapshots stay atomic across split UTF-8, errors and duplicate IDs", async () => {
  const m = new Manager();
  const list = m.refresh(),
    req = task();
  const record = JSON.stringify(item(a, "容器", "exited"));
  const bytes = encoder.encode(record);
  const cut = record.indexOf("容") + 1;
  for (const data of [bytes.slice(0, cut), bytes.slice(cut)])
    deliver({ Chunk: { id: req.id, data, stderr: false } });
  chunk(req.id, "\n");
  expect(m.items()).toEqual([]);
  reply(req.id, "");
  await list;
  expect(m.items()[0].Names).toBe("容器");
  const duplicate = m.refresh(),
    second = task();
  chunk(second.id, record + "\n");
  chunk(second.id, record + "\n");
  reply(second.id, "");
  await duplicate;
  expect(m.error()).toContain("unique");
  expect(m.items()).toEqual([]);
});

test("streamed logs preserve split UTF-8 and bound long lines", () => {
  const stream = new LogBuffer();
  const bytes = encoder.encode("日志🌐\nnext");
  stream.append(bytes.slice(0, 8));
  expect(stream.append(bytes.slice(8))).toEqual(["日志🌐", "next"]);
  expect(stream.append(encoder.encode("x".repeat(5000) + "\nOK"))).toEqual([
    "日志🌐",
    "next" + "x".repeat(1020),
    "OK",
  ]);
  expect(stream.append(encoder.encode("\nline".repeat(300)))).toHaveLength(160);
});

test("sampling keeps 60 points without mutating old views", () => {
  let s: Stats | undefined;
  for (let i = 0; i < 72; i++) s = sampled(s, { CPUPerc: i + "%", MemPerc: "5%" });
  const more = sampled(s, { CPUPerc: "150%", MemPerc: "--" });
  expect(s!.cpuHistory).toHaveLength(60);
  expect(s!.cpuHistory.at(-1)).toBe(0.71);
  expect(more.cpuHistory.at(-1)).toBe(1);
  expect(more.memHistory).toHaveLength(60);
});
