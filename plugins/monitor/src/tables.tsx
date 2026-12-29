/** @jsxImportSource @terust/solid */
import { Show, For } from "solid-js";
import { Row, Column, Text, Native, Button, Divider, PropertyList } from "@terust/solid";
import { m, read, layout, theme, mode, sample, rows, clock, fmt, inspect } from "./state";
import { mounts, processBar, processTable, memory } from "./widgets";
import { Tab } from "./tab";

export function Processes() {
  const width = () => layout().w * 0.625;
  const query = read(() => m.query);
  const sort = read(() => m.sort);
  const bar = () => {
    query();
    theme();
    mode();
    return processBar(sample());
  };
  const table = () => {
    query();
    sort();
    theme();
    return processTable(sample(), width(), layout().lower, rows()!.procs);
  };
  return (
    <Column
      background={theme().panel}
      border={theme().border}
      radius={theme().radius.lg}
      width={width()}
      height={layout().lower}
    >
      <Native view={bar()} />
      <Native view={table()} />
    </Column>
  );
}

export function Files() {
  const index = read(() => Number(m.inodes));
  const list = () => {
    index();
    theme();
    return mounts(rows()!.files);
  };
  return (
    <Column
      background={theme().panel}
      border={theme().border}
      radius={theme().radius.lg}
      height={layout().lower}
      flex
    >
      <Row height={46} gap={2} padding={[13, 0]}>
        <Text flex bold size={16}>
          Filesystems
        </Text>
        <Row gap={2} background={theme().canvas} padding={3} radius={9}>
          <For each={["Space", "Inodes"]}>
            {(name, j) => (
              <Tab
                active={index() === j()}
                label={name}
                onClick={() => {
                  m.inodes = !!j();
                  m.change();
                }}
              />
            )}
          </For>
        </Row>
      </Row>
      <Divider />
      <Show
        when={rows()!.files.length}
        fallback={
          <Column flex center>
            <Text size={theme().font.caption} color={theme().muted}>
              Filesystem counters unavailable
            </Text>
          </Column>
        }
      >
        <Native view={list()} />
      </Show>
    </Column>
  );
}

export function Inspector() {
  const process = () => rows()!.procs.find((v) => v.pid === inspect());
  return (
    <Show when={process()} keyed>
      {(v) => {
        const s = sample();
        const fields = [
          ["User", v.user],
          ["State", v.state],
          ["Threads", String(v.threads)],
          ["Host CPU", fmt(v.cpu, 1, "%")],
          ["Resident memory", memory(v.rss)],
          ["Share of RAM", fmt((v.rss / 1024 / s.total) * 100, 2, "%")],
          ["Read rate", fmt(v.read, 2, " MiB/s")],
          ["Write rate", fmt(v.write, 2, " MiB/s")],
        ];

        return (
          <Column center flex style={{ background: theme().overlay }}>
            <Column
              background={theme().panel}
              border={theme().border}
              radius={theme().radius.lg}
              width={390}
              gap={6}
              padding={[20, 16]}
            >
              <Row>
                <Text bold size={18} flex>
                  {v.name}
                </Text>
                <Button icon="x" onClick={() => m.escape()}>
                  {"Close"}
                </Button>
              </Row>
              <Text size={theme().font.caption} color={theme().muted}>
                {"PID " + v.pid + " · " + clock(s.time) + " UTC"}
              </Text>
              <Divider />
              <PropertyList rowHeight={26} items={fields.map(([label, value]) => ({ label, value }))} />
            </Column>
          </Column>
        );
      }}
    </Show>
  );
}
