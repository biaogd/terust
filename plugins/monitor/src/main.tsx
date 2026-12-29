/** @jsxImportSource @terust/solid */
import { createMemo, For, Show } from "solid-js";
import {
  Row,
  Column,
  Text,
  StretchRow,
  Stack,
  Badge,
  Button,
  Icon,
  Sparkline,
  TITLEBAR_HEIGHT,
  onMount,
  onEscape,
  onDisconnect,
  render,
} from "@terust/solid";
import { main, mainValue } from "./model";
import { preview } from "./design";
import { spark } from "./chart";
import {
  sync,
  m,
  read,
  theme,
  mode,
  shot,
  sample,
  resource,
  selected,
  paused,
  offline,
  inspect,
  message,
  layout,
  fmt,
  fills,
  inks,
  icons,
} from "./state";
import { Metrics, Graph, Breakdown } from "./charts";
import { Processes, Files, Inspector } from "./tables";

function Controls() {
  const interval = read(() => m.interval);
  const status = read(() =>
    m.offline
      ? "Disconnected"
      : m.selected
        ? "Inspecting"
        : m.paused
          ? "Paused"
          : m.repeat
            ? "Live"
            : "Sampling",
  );
  const once = read(() => m.paused && !m.repeat && !m.selected);
  return (
    <Row height={30} gap={9}>
      <Button
        icon="paint"
        height={28}
        size={12}
        background={theme().panel}
        onClick={() => preview(mode() === "dark" ? "light" : mode() === "light" ? "system" : "dark")}
        tooltip="Cycle appearance · Dark / Light / System"
      >
        {mode() === "system" ? "Auto" : mode() === "dark" ? "Dark" : "Light"}
      </Button>
      <Badge
        size={12}
        color={offline() ? theme().danger : status() === "Live" ? theme().accent : theme().warning}
      >
        {status()}
      </Badge>
      <Show when={!offline()}>
        <Row
          gap={6}
          height={28}
          padding={[9, 0]}
          radius={7}
          size={12}
          color={theme().secondary}
          hover={theme().hover}
          background={theme().control}
          onClick={() => m.cycle()}
          tooltip="Cycle sampling delay · 1 / 2 / 5 / 10 seconds"
        >
          <Icon name="refresh" side={13} />
          <Text>{interval() + "s"}</Text>
        </Row>
        <Button
          height={28}
          size={12}
          variant="primary"
          background={theme().accent}
          icon={once() ? "refresh" : paused() || selected() ? "play" : undefined}
          onClick={() => m.toggle()}
        >
          {once() ? "Sample" : paused() || selected() ? "Resume" : "Pause"}
        </Button>
      </Show>
    </Row>
  );
}

const labels = ["CPU", "Memory", "Network", "Disk I/O"];
function Overview() {
  const width = () => (layout().w - 3 * layout().gap) / 4;
  const compact = () => width() < 204 || layout().overview < 78;
  const sparkWidth = () => Math.min(width() * 0.38, width() - (compact() ? 125 : 152), 162);
  const last = createMemo(() => m.history.indexOf(sample()));
  return (
    <Column gap={layout().gap} width={layout().w}>
      <StretchRow height={layout().overview} gap={layout().gap}>
        <For each={labels}>
          {(label, index) => {
            const i = index(),
              [title, unit] = main[i];
            const active = () => resource() === i;
            const color = () => inks()[i];
            const value = () => mainValue(sample(), i);
            const small = () => i >= 2 && value() > 0 && value() < 0.1;
            const text = createMemo(() =>
              small() ? fmt(value() * 1024, 1) : fmt(value(), i < 2 ? 1 : 2, i < 2 ? unit : ""),
            );
            const suffix = () => (small() ? "KiB/s" : "MiB/s");
            const trend = () => {
              const values: number[] = [];
              const limit = Math.min(40, Math.floor(sparkWidth() / 2.5));
              sample(); // the retained history can slide without changing its length
              for (let k = last(); k >= 0 && k > last() - limit; k--) {
                const n = mainValue(m.history[k], i);
                if (!Number.isFinite(n)) break;
                values.push(n);
                if (m.history[k].gap) break;
              }
              return spark(values.reverse());
            };
            return (
              <Row
                width={width()}
                height={layout().overview}
                gap={6}
                padding={[compact() ? 10 : 16, 0]}
                radius={theme().radius.lg}
                hover={fills()[i]}
                border={active() ? color() : theme().border}
                background={active() ? fills()[i] : theme().panel}
                tooltip={title + " · " + text() + (i < 2 ? "" : " " + suffix())}
                onClick={() => {
                  m.resource = i;
                  m.metric = -1;
                  m.change();
                }}
              >
                <Column flex gap={compact() ? 2 : 5}>
                  <Row gap={7}>
                    <Icon name={icons[i]} side={16} color={color()} />
                    <Text size={13} color={active() ? color() : theme().secondary} bold>
                      {label}
                    </Text>
                  </Row>
                  <Row gap={4}>
                    <Text bold size={compact() || text().length > 6 ? 19 : width() < 250 ? 23 : 27}>
                      {text()}
                    </Text>
                    {i >= 2 && (
                      <Text size={11} color={theme().muted}>
                        {suffix()}
                      </Text>
                    )}
                  </Row>
                </Column>
                <Sparkline
                  values={trend()}
                  color={color()}
                  variant={i === 1 ? "Step" : i === 3 ? "Bar" : "Area"}
                  width={sparkWidth()}
                  height={compact() ? 32 : 45}
                />
              </Row>
            );
          }}
        </For>
      </StretchRow>
    </Column>
  );
}

function Loading() {
  return (
    <Column
      width={layout().width}
      height={layout().height}
      background={theme().canvas}
      color={theme().foreground}
    >
      <Column center flex gap={12}>
        <Icon name="activity" side={42} color={theme().accent} />
        <Text bold size={19}>
          Linux server monitor
        </Text>
        <Text size={theme().font.caption} color={theme().muted} wrap width={470}>
          {offline() || paused() ? message() : "Waiting for the first sample…"}
        </Text>
      </Column>
    </Column>
  );
}

function Dashboard() {
  const error = read(() => !!m.error);
  const info = () => {
    const s = sample();
    return (
      s.cores.length +
      " vCPU · " +
      fmt(s.total, 1, " GiB") +
      " RAM · " +
      s.os +
      " · Up " +
      Math.floor(s.up / 86400) +
      "d " +
      Math.floor((s.up / 3600) % 24) +
      "h · UTC"
    );
  };
  return (
    <Stack width={layout().width} height={layout().height} color={theme().foreground}>
      <Column
        width={layout().width}
        height={layout().height}
        background={theme().canvas}
        color={theme().foreground}
      >
        <Column gap={layout().gap} padding={layout().gap} flex>
          <Overview />
          <Row gap={layout().gap} height={layout().top}>
            <Graph />
            <Show when={layout().side}>
              <Breakdown />
            </Show>
          </Row>
          <Column
            background={theme().panel}
            border={theme().border}
            radius={theme().radius.lg}
            height={layout().strip + 10}
            padding={4}
          >
            <Metrics />
          </Column>
          <Row gap={layout().gap} height={layout().lower}>
            <Processes />
            <Files />
          </Row>
        </Column>
        <Row height={30} gap={10} padding={[layout().gap + 6, 0]}>
          <Text size={theme().font.caption} color={theme().muted} width={layout().w * 0.46}>
            {info()}
          </Text>
          <Text
            flex
            size={12}
            tooltip={message()}
            color={offline() || error() ? theme().danger : theme().muted}
          >
            {message()}
          </Text>
        </Row>
      </Column>
      <Show when={inspect() != null}>
        <Inspector />
      </Show>
    </Stack>
  );
}

function App() {
  return (
    <Column
      width={layout().width}
      height={layout().full}
      background={theme().canvas}
      color={theme().foreground}
    >
      <Row height={TITLEBAR_HEIGHT} padding={[12, 0]} gap={10}>
        <Show when={!inspect()}>
          <Controls />
        </Show>
      </Row>
      <Show when={shot()} fallback={<Loading />}>
        <Dashboard />
      </Show>
    </Column>
  );
}

render(
  () => {
    onMount(() => m.run());
    onEscape(() => m.escape());
    onDisconnect(() => m.disconnect());
    return <App />;
  },
  { syncTheme: true, beforeFlush: sync },
);
