/** @jsxImportSource @terust/solid */
import { createMemo, Show, For } from "solid-js";
import {
  Row,
  Column,
  Text,
  StretchRow,
  Gauge,
  Icon,
  Heatmap,
  DonutChart,
  timeSeries,
  TimeSeriesChart,
  type TimeSeries,
} from "@terust/solid";
import { axisLabel, ceiling, chartRange, coreHistory } from "./chart";
import { main, detail } from "./model";
import type { Shot } from "./collect";
import {
  m,
  read,
  sample,
  layout,
  resource,
  metric,
  core,
  selected,
  paused,
  offline,
  theme,
  channels,
  inks,
  fills,
  icons,
  fmt,
  clock,
} from "./state";
import { Tab } from "./tab";

const timestamps = new WeakMap<Shot, string>();
let lastSeries = "",
  labelsByShot = new WeakMap<Shot, string>();
let plotCache: { key: string; series: TimeSeries } | undefined;
function plot(s: Shot) {
  const [title, unit, names, p] = m.spec,
    visible = m.visible();
  const cpu = m.resource === 0 && m.metric < 0;

  const end = m.end,
    utc = Math.max(0, Math.floor(s.time + end - s.up));
  const dense = visible.length > 360;
  const series = [m.resource, m.metric, m.core].join(":");
  if (series !== lastSeries) {
    labelsByShot = new WeakMap();
    lastSeries = series;
  }
  const key = [series, m.range, end, visible[0].id, visible[visible.length - 1].id].join("/");
  if (plotCache?.key !== key) {
    const chart = timeSeries(visible, {
      end,
      range: chartRange(m.range, end - visible[0].up),
      max: (peak) => ceiling(peak, unit === "%"),
      timestamp: (shot) => shot.up,
      channels: {
        count: names.length,
        offset: !m.resource && !m.metric ? (shot) => m.offset(shot) : m.offset(s),
      },
      label: (shot, off) => {
        let time = timestamps.get(shot);
        if (!time) {
          time = clock(shot.time);
          timestamps.set(shot, time);
        }
        if (dense) return time;
        let label = labelsByShot.get(shot);
        if (!label) {
          label = time + "  " + names.map((k, j) => k + " " + fmt(shot.values[off + j], p, unit)).join(" · ");
          labelsByShot.set(shot, label);
        }
        return label;
      },
    });
    // timeSeries averages all channels. The system trace is a subset
    // of busy CPU, so the summary must average the total channel alone.
    if (cpu) {
      let sum = 0,
        count = 0;
      for (const shot of visible) {
        if (!Number.isFinite(shot.values[0])) continue;
        sum += shot.values[0];
        count++;
      }
      chart.average = sum / count;
    }
    plotCache = { key, series: chart };
  }

  return { chart: plotCache.series, count: visible.length, cpu, utc, end, title, unit, names, p };
}

export function Graph() {
  const data = read(() => plot(sample()));
  const range = read(() => m.range);
  const colors = createMemo(() => channels().slice(0, data().names.length));
  const summary = () => {
    const { chart, p, unit } = data();
    return "Avg  " + fmt(chart.average, p, unit) + "    ·    Peak  " + fmt(chart.peak, p, unit);
  };
  const chartProps = (): Parameters<typeof TimeSeriesChart>[0] => {
    const { names, chart, unit, utc, end, count } = data();
    const stepped =
      (resource() === 0 && metric() === 4) || (resource() === 2 && (metric() === 3 || metric() === 5));
    const bars = names.length === 1 && unit === "/s" && count < layout().plot / 4;
    return {
      variant: stepped ? "Step" : bars ? "Bar" : "Area",
      showLatest: !selected(),
      series: chart,
      colors: colors(),
      height: Math.max(48, layout().top - 106),
      selected: selected(),
      onSelect: (id) => m.pick(id),
      formatTime: (t) => clock(Math.max(0, utc + (t - end))),
      formatValue: (v) => axisLabel(v, unit === "%"),
      empty: m.history.length < 2 ? "Waiting for a second sample…" : "No data for this interval",
    };
  };
  return (
    <Column
      background={theme().panel}
      border={theme().border}
      radius={theme().radius.lg}
      width={layout().plot}
      height={layout().top}
      padding={[16, 10]}
      gap={6}
    >
      <Row height={32} gap={10}>
        <Text bold size={16}>
          {!resource() && !metric() ? "CPU core " + core() : data().title}
        </Text>
        <Column flex />
        <Show when={selected()}>
          <Row gap={2} background={theme().canvas} padding={2} radius={8}>
            <Tab label="‹" onClick={() => m.pick(selected()! - 1)} />
            <Tab label="›" onClick={() => m.pick(selected()! + 1)} />
            <Tab
              active
              label={paused() || offline() ? "Latest" : "Back to live"}
              onClick={() => m.resume()}
            />
          </Row>
        </Show>
        <Show when={!selected() && data().chart.count > 0}>
          <Row
            size={12}
            gap={5}
            color={colors()[0]}
            padding={[7, 5]}
            radius={6}
            hover={theme().hover}
            onClick={() => m.peak()}
          >
            <Icon name="activity" side={15} />
            <Text>
              {metric() >= 0 && data().names.length > 1 ? data().names[0] + " peak" : "Inspect peak"}
            </Text>
          </Row>
        </Show>
        <Row gap={2} background={theme().canvas} padding={3} radius={9}>
          <For each={[60, 300, 900]}>
            {(t) => (
              <Tab
                active={range() === t}
                label={t / 60 + "m"}
                onClick={() => {
                  m.range = t;
                  if (selected()) m.anchor = Math.min(m.latest.up, sample().up + t / 2);
                  m.change();
                }}
              />
            )}
          </For>
        </Row>
      </Row>
      <Row height={19} gap={14}>
        <For each={data().names}>
          {(k, i) => (
            <Row gap={6}>
              <Column height={7} width={7} radius={4} background={colors()[i()]} />
              <Text size={12} color={colors()[i()]}>
                {k + "  " + fmt(sample().values[m.offset(sample()) + i()], data().p, data().unit)}
              </Text>
            </Row>
          )}
        </For>
        <Show when={data().names.length === 1 || data().cpu}>
          <Text color={theme().muted} size={12}>
            {summary()}
          </Text>
        </Show>
        <Column flex />
        <Text mono size={11} color={selected() ? colors()[0] : theme().muted}>
          {clock(sample().time) + " UTC"}
        </Text>
      </Row>
      <TimeSeriesChart {...chartProps()} />
    </Column>
  );
}

const page = read(() => m.page);
const start = createMemo(() =>
  Math.min(page() * 8, Math.floor(Math.max(0, (sample()?.cores.length ?? 0) - 1) / 8) * 8),
);
const cores = createMemo(() => sample()?.cores.slice(start(), start() + 8) ?? []);
function selectCore(n: number) {
  m.metric = m.metric === 0 && m.core === n ? -1 : 0;
  m.core = n;
  m.change();
}
function step(delta: number) {
  m.page = start() / 8 + delta;
  m.change();
}

function CorePicker() {
  return (
    <>
      <Row gap={4} size={12}>
        <Text color={theme().muted}>{"Cores · " + sample().cores.length}</Text>
        <Show when={start() > 0}>
          <Text padding={[4, 0]} onClick={() => step(-1)}>
            ‹
          </Text>
        </Show>
        <Show when={start() + 8 < sample().cores.length}>
          <Text padding={[4, 0]} onClick={() => step(1)}>
            ›
          </Text>
        </Show>
      </Row>
      <Row gap={3}>
        <For each={cores()}>
          {(n, j) => {
            const v = () => sample().values[84 + start() + j()];
            return (
              <Column
                height={18}
                width={layout().w - 10 < 1100 ? 11 : 15}
                radius={3}
                background={theme().control}
                hover={theme().hover}
                tooltip={"CPU " + n + " · " + fmt(v(), 1, "%")}
                onClick={() => selectCore(n)}
              >
                <Column flex />
                <Column
                  height={Math.min(18, Math.max(v() > 0 ? 2 : 0, (v() || 0) * 0.18))}
                  background={metric() === 0 && core() === n ? theme().foreground : inks()[0]}
                />
              </Column>
            );
          }}
        </For>
      </Row>
    </>
  );
}

export function Metrics() {
  const w = () => layout().w - 10,
    compact = () => w() < 1100;
  return (
    <Column gap={0} width={w()}>
      <StretchRow height={layout().strip} gap={0}>
        <For each={detail[resource()]}>
          {([title, unit, names, precision], index) => {
            const i = index(),
              r = resource();
            const active = () => metric() === i;
            if (!r && !i)
              return (
                <Column
                  center
                  height={layout().strip}
                  width={w() / 6}
                  gap={3}
                  padding={[4, 0]}
                  radius={8}
                  background={active() ? fills()[r] : theme().panel}
                >
                  <CorePicker />
                </Column>
              );
            const label = () =>
              !r && i === 1
                ? "Load · 1/5/15m"
                : r === 1 && i === 2
                  ? "Swap / " + fmt(sample().swap, 1, " GiB")
                  : title + (unit === "%" ? "" : unit);
            const summary = createMemo(() =>
              names
                .map((_, j) =>
                  fmt(sample().values[12 + 18 * r + 3 * i + j], precision, unit === "%" ? "%" : ""),
                )
                .join(" / "),
            );
            return (
              <Column
                center
                height={layout().strip}
                width={w() / 6}
                gap={3}
                padding={[4, 0]}
                radius={8}
                background={active() ? fills()[r] : theme().panel}
                tooltip={label() + " · " + summary()}
                hover={theme().hover}
                onClick={() => {
                  m.metric = active() ? -1 : i;
                  m.change();
                }}
              >
                <Text color={active() ? inks()[r] : theme().muted} size={compact() ? 11 : 12}>
                  {label()}
                </Text>
                <Text bold size={compact() || summary().length > 16 ? 12 : 14}>
                  {summary()}
                </Text>
              </Column>
            );
          }}
        </For>
      </StretchRow>
    </Column>
  );
}

function Activity() {
  const columns = () => Math.floor((layout().side - 110) / 10);
  const rows = createMemo(() => coreHistory(m.history, sample(), columns(), cores()));
  const row = () => Math.min(28, Math.floor((layout().top - 99) / (cores().length || 1)));
  const busy = () => sample().values[0];
  return (
    <>
      <Row gap={10}>
        <Gauge
          width={48}
          height={48}
          value={Math.min(100, Math.max(0, busy() || 0))}
          label={<Icon name={"chip"} side={17} color={theme().accent} />}
        />
        <Column gap={3}>
          <Text bold size={16}>
            Core activity
          </Text>
          <Text size={12} color={theme().muted}>
            {sample().cores.length + " vCPU"}
          </Text>
        </Column>
        <Column flex />
        <Text bold size={18}>
          {fmt(busy(), 1, "%")}
        </Text>
      </Row>
      <Column flex />
      <Show when={!cores().length}>
        <Text color={theme().muted} size={12}>
          No per-core counters
        </Text>
      </Show>
      <For each={cores()}>
        {(id, i) => {
          const active = () => metric() === 0 && id === core();
          const reading = () => fmt(sample().values[84 + start() + i()], 0, "%");
          return (
            <Row
              height={row()}
              gap={6}
              radius={4}
              hover={theme().hover}
              onClick={() => selectCore(id)}
              tooltip={"CPU " + id + " · " + reading()}
              size={11}
              color={active() ? theme().accent : theme().secondary}
            >
              <Text mono width={28}>
                {"C" + id}
              </Text>
              <Heatmap
                columns={columns()}
                flex={true}
                height={Math.min(18, row() - 2)}
                values={rows()[i()]}
                low={theme().control}
                high={active() ? theme().info : theme().accent}
              />
              <Text mono width={34}>
                {reading()}
              </Text>
            </Row>
          );
        }}
      </For>
      <Column flex />
      <Row size={11} gap={6} color={theme().muted}>
        <Text>Recent samples</Text>
        <Column flex />
        <Text>0%</Text>
        <Heatmap
          width={68}
          height={10}
          columns={6}
          values={[0, 0.2, 0.4, 0.6, 0.8, 1]}
          low={theme().control}
          high={theme().accent}
        />
        <Text>100%</Text>
      </Row>
    </>
  );
}

function Split() {
  const ram = () => resource() === 1;
  const pair = createMemo(() => {
    const s = sample(),
      i = resource() * 3;
    return ram() ? [s.total - s.values[30], s.values[30]] : [s.values[i], s.values[i + 1]];
  });
  const size = () => Math.min(126, layout().top - 102);
  const names = () => (ram() ? ["Used", "Available"] : main[resource()][2]);
  return (
    <>
      <Row>
        <Text bold size={16}>
          {["", "Physical RAM", "Traffic split", "Disk activity"][resource()]}
        </Text>
        <Column flex />
        <Text size={12} color={theme().muted}>
          {ram() ? fmt(sample().total, 1, " GiB") : "MiB/s"}
        </Text>
      </Row>
      <Column flex />
      <Row center>
        <DonutChart
          width={size()}
          height={size()}
          values={pair().every((v) => v >= 0 && Number.isFinite(v)) ? pair() : [0, 0]}
          colors={channels()}
          label={<Icon name={icons[resource()]} side={28} color={channels()[0]} />}
        />
      </Row>
      <Column flex />
      <For each={names()}>
        {(name, i) => (
          <Row gap={7} height={23} size={13}>
            <Column width={7} height={7} radius={4} background={channels()[i()]} />
            <Text color={theme().secondary}>{name}</Text>
            <Column flex />
            <Text bold>{fmt(pair()[i()], 2, ram() ? " GiB" : " MiB/s")}</Text>
          </Row>
        )}
      </For>
    </>
  );
}

export function Breakdown() {
  return (
    <Column
      background={theme().panel}
      border={theme().border}
      radius={theme().radius.lg}
      width={layout().side}
      height={layout().top}
      padding={14}
    >
      <Show when={!resource()} fallback={<Split />}>
        <Activity />
      </Show>
    </Column>
  );
}
