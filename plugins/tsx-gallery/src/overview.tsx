/** @jsxImportSource @terust/solid */
import { createSignal } from "solid-js";
import {
  Badge,
  Button,
  Column,
  DonutChart,
  Divider,
  EmptyState,
  Icon,
  Row,
  ScrollView,
  Search,
  Spacer,
  Sparkline,
  StretchRow,
  Text,
  TimeSeriesChart,
  getTheme,
  timeSeries,
} from "@terust/solid";
import { Label, Surface, Tile, Ribbon, mix, formatCount, editorBackground } from "./workspace";

export const services = [
  { name: "Web", icon: "net", tone: "accent", runtime: "nginx", requests: 842, latency: 18, replicas: 8 },
  { name: "Worker", icon: "bolt", tone: "info", runtime: "node", requests: 306, latency: 42, replicas: 6 },
  { name: "Cache", icon: "disk", tone: "purple", runtime: "redis", requests: 1280, latency: 3, replicas: 4 },
] as const;

const cpu = [
  28, 30, 31, 29, 36, 37, 42, 38, 41, 54, 61, 57, 59, 46, 41, 43, 36, 39, 38, 35, 32, 34, 31, 27, 31, 34, 41,
  44, 39, 45, 52, 55, 53, 63, 68, 77, 72, 74, 62, 56, 52, 58, 54, 43, 40, 41, 35, 31, 33, 32, 37, 42, 39, 43,
  51, 49, 57, 68, 66, 73, 81, 78, 71, 72, 64, 57, 59, 54, 48, 51, 44, 49, 53, 52, 58, 55, 61, 64, 62, 66,
];
const memory = [28, 28, 30, 33, 32, 38, 41, 40, 35, 34, 36, 31, 29, 30, 32, 34];
const latency = [19, 22, 18, 29, 36, 23, 19, 24, 21, 16, 23, 27, 19, 32, 36, 24, 18];
const clock = (minutes: number) =>
  Math.floor(minutes / 60) + ":" + String(Math.round(minutes % 60)).padStart(2, "0");
const samples = cpu.map((value, id) => {
  const time = 600 + (id * 60) / (cpu.length - 1);
  const mem = memory[Math.round((id * (memory.length - 1)) / (cpu.length - 1))];
  const ms = latency[(id + latency.length - (cpu.length % latency.length)) % latency.length];
  return {
    id,
    time,
    values: [value, mem],
    ms,
    label: clock(Math.round(time)) + "   CPU " + value + "%   Memory " + mem + "%",
  };
});
const windows = [15, 30, 60].map((range) => timeSeries(samples, { end: 660, range, max: 100 }));
const throughput = services.reduce((n, s) => n + s.requests, 0);
const replicas = services.reduce((n, s) => n + s.replicas, 0);
const cpuStats = windows.map(({ points }) => {
  const values = points.map((p) => cpu[p.id]);
  return {
    peak: Math.max(...values),
    average: Math.round(values.reduce((n, v) => n + v, 0) / values.length),
  };
});

function Summary({ width }: { width: number }) {
  const t = getTheme();
  const compact = width < 610;
  return (
    <Surface padding={[compact ? 15 : 23, 0]} gap={0} background={mix(t.panel, t.purple, 0.045)}>
      <Row height={compact ? 120 : 155} gap={compact ? 8 : 20}>
        <Column gap={3}>
          <Label size={11} mono color={t.secondary}>
            <Icon name="activity" side={14} color={t.accent} /> TOTAL THROUGHPUT
          </Label>
          <Row gap={9}>
            <Text size={compact ? 32 : 44} bold>
              {formatCount(throughput)}
            </Text>
            <Label mono size={13}>
              req/s
            </Label>
          </Row>
          <Label size={12}>
            <Badge size={12}>{services.length + " services"}</Badge>
            {"  /  " + replicas + " replicas"}
          </Label>
        </Column>
        <Column flex height={compact ? 110 : 148}>
          <Ribbon />
        </Column>
        {width >= 850 && [
          <Column width={1} height={90} background={t.border} />,
          <DonutChart
            width={98}
            height={98}
            colors={services.map((s) => t[s.tone])}
            values={services.map((s) => s.requests)}
            label={<Icon name="net" side={26} color={t.secondary} />}
          />,
          <Column width={135} gap={10}>
            {services.map((s) => (
              <Row key={s.name}>
                <Badge size={12} color={t[s.tone]}>
                  {s.name}
                </Badge>
                <Spacer />
                <Text mono size={12}>
                  {formatCount(s.requests)}
                </Text>
              </Row>
            ))}
          </Column>,
        ]}
      </Row>
    </Surface>
  );
}

export function createOverview() {
  const [selected, setSelected] = createSignal<number | null>(null),
    [windowIndex, setWindowIndex] = createSignal(2),
    [query, setQuery] = createSignal("");
  return (width: number, details: () => void) => {
    const t = getTheme(),
      compact = width < 690,
      wide = width >= 855;
    const rows = services.filter((s) => s.name.toLowerCase().includes(query().toLowerCase()));
    const history = windows[windowIndex()];
    const { peak, average } = cpuStats[windowIndex()];
    const point = selected();
    const sample = samples[point ?? cpu.length - 1];
    const recent = samples.slice(Math.max(history.points[0].id, sample.id - 35), sample.id + 1);
    const readings = [
      {
        label: "CPU usage",
        icon: "chip",
        color: t.accent,
        value: sample.values[0] + "%",
        values: recent.map((s) => s.values[0]),
        variant: "Area",
      },
      {
        label: "Memory",
        icon: "layers",
        color: t.info,
        value: sample.values[1] + "%",
        values: recent.map((s) => s.values[1]),
        variant: "Step",
      },
      {
        label: "Web latency",
        icon: "clock",
        color: t.purple,
        value: sample.ms + " ms",
        values: recent.slice(-17).map((s) => s.ms),
        variant: "Bar",
      },
    ] as const;
    const chart = (
      <Surface flex={wide} gap={10} padding={16}>
        <Row gap={8}>
          <Text size={16} bold>
            Resource history
          </Text>
          <Spacer />
          <Row padding={3} gap={2} background={t.canvas} radius={9}>
            {["15m", "30m", "1h"].map((unit, id) => (
              <Button
                key={unit}
                scale="sm"
                height={23}
                width={43}
                background={windowIndex() === id ? t.control : t.canvas}
                color={windowIndex() === id ? t.foreground : t.muted}
                onClick={() => {
                  setWindowIndex(id);
                  setSelected(null);
                }}
              >
                {unit}
              </Button>
            ))}
          </Row>
        </Row>
        <Row gap={14} height={20}>
          <Badge size={12}>CPU</Badge>
          <Badge size={12} color={t.info}>
            Memory
          </Badge>
          {width >= 690 && <Label size={11}>{"CPU peak " + peak + "%   ·   Avg " + average + "%"}</Label>}
          <Spacer />
          {point === null ? (
            <Label size={11}>Select a point</Label>
          ) : (
            <Button scale="sm" height={21} variant="ghost" icon="x" onClick={() => setSelected(null)}>
              {clock(Math.round(sample.time)) + " UTC"}
            </Button>
          )}
        </Row>
        <TimeSeriesChart
          series={history}
          height={compact ? 120 : 154}
          variant="Area"
          colors={[t.accent, t.info]}
          selected={point}
          onSelect={(id) => setSelected(id === point ? null : id)}
          axisWidth={34}
          formatTime={clock}
          formatValue={(v) => v + "%"}
        />
      </Surface>
    );
    const stats = (
      <Surface width={wide ? Math.min(342, width * 0.3) : undefined} gap={10} padding={[16, 14]}>
        <Row height={23}>
          <Text bold size={15}>
            Readings
          </Text>
          <Spacer />
          <Label mono size={11} color={point === null ? t.muted : t.accent}>
            {clock(Math.round(sample.time)) + " UTC"}
          </Label>
        </Row>
        {readings.map((m, i) => [
          i > 0 && <Divider background={t.control} />,
          <Row key={m.label} height={57} gap={12}>
            <Column gap={2}>
              <Label>
                <Icon name={m.icon} side={14} color={m.color} />
                {m.label}
              </Label>
              <Text size={22} bold>
                {m.value}
              </Text>
            </Column>
            <Spacer />
            {recent.length > 1 && (
              <Sparkline
                width={wide ? Math.min(144, width * 0.12) : 144}
                height={44}
                variant={m.variant}
                color={m.color}
                values={m.values.map((n) => n / (m.variant === "Bar" ? 40 : m.variant === "Step" ? 55 : 90))}
              />
            )}
          </Row>,
        ])}
      </Surface>
    );
    return (
      <ScrollView id="overview" gap={14}>
        <Summary width={width} />
        {wide ? (
          <StretchRow gap={14}>
            {chart}
            {stats}
          </StretchRow>
        ) : (
          [chart, stats]
        )}
        <Surface padding={0} gap={0}>
          <Row padding={[18, 11]} gap={12}>
            <Text size={16} bold>
              Services
            </Text>
            <Spacer />
            <Row radius={9} background={query() ? editorBackground() : undefined}>
              <Search
                id="filter"
                width={compact ? 126 : 184}
                height={30}
                placeholder="Find service"
                value={query()}
                onChange={setQuery}
              />
            </Row>
            <Button scale="sm" icon="braces" onClick={details} tooltip="Service details">
              {width >= 520 && "Service details"}
            </Button>
          </Row>
          <Divider background={t.control} />
          {rows.length ? (
            rows.map((s) => (
              <Row key={s.name} padding={[18, 0]} height={49} gap={10} hover={t.canvas}>
                <Tile icon={s.icon} color={t[s.tone]} />
                <Text bold flex size={13}>
                  {s.name}
                </Text>
                {!compact && (
                  <Label flex mono>
                    {s.runtime}
                  </Label>
                )}
                {width >= 510 && (
                  <Label flex>
                    {width >= 920 && (
                      <Row width={60} gap={3}>
                        {Array.from({ length: s.replicas }, (_, i) => (
                          <Column key={i} height={13} width={4} radius={2} background={t[s.tone]} />
                        ))}
                      </Row>
                    )}
                    {s.replicas + " replicas"}
                  </Label>
                )}
                {width >= 425 && (
                  <Label flex mono>
                    {formatCount(s.requests) + " req/s"}
                  </Label>
                )}
                <Label width={65}>{s.latency + " ms"}</Label>
                <Badge width={82} size={12}>
                  Running
                </Badge>
              </Row>
            ))
          ) : (
            <Column height={146}>
              <EmptyState title="No matches" hint="Clear the service filter" />
            </Column>
          )}
        </Surface>
      </ScrollView>
    );
  };
}
