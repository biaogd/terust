/** @jsxImportSource @terust/solid */
import { createSignal } from "solid-js";
import {
  Badge,
  Button,
  Column,
  Constraints,
  DataTable,
  DatePicker,
  DonutChart,
  DropdownMenu,
  Gauge,
  Heatmap,
  Icon,
  MultiSelect,
  Progress,
  PropertyPanel,
  Row,
  ScrollView,
  Spacer,
  Sparkline,
  StackedChart,
  StretchRow,
  Text,
  getTheme,
  type ControlSize,
  type Key,
  type TableSort,
} from "@terust/solid";
import { Label, Surface, mix, formatCount } from "./workspace";

const days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const traffic = [42, 55, 58, 47, 64, 27, 31].map((web, id) => {
  const jobs = [21, 18, 23, 32, 19, 12, 14][id];
  return { id, values: [web, jobs], label: days[id] + "   Web " + web + "k   Jobs " + jobs + "k" };
});
const totals = [0, 1].map((channel) => traffic.reduce((sum, d) => sum + d.values[channel], 0));
// Distribute each daily total across the hours. Both charts share these
// integer buckets so switching granularity never changes the total.
const hourly = traffic.flatMap(({ values }, day) => {
  const weights = Array.from(
    { length: 24 },
    (_, h) =>
      0.08 +
      0.58 * Math.exp(-(((h - 10 - (day % 2)) / 2.6) ** 2)) +
      0.74 * Math.exp(-(((h - 16 + (day % 3)) / 2.2) ** 2)) +
      ((h * 7 + day * 3) % 13) / 65,
  );
  const sum = weights.reduce((a, b) => a + b, 0);
  let cumulative = 0;
  return weights.map((weight, h) => {
    const before = cumulative;
    cumulative += weight;
    const counts = values.map(
      (k) => Math.round((1000 * k * cumulative) / sum) - Math.round((1000 * k * before) / sum),
    );
    const count = counts[0] + counts[1];
    return {
      id: day * 24 + h,
      values: counts,
      count,
      label: days[day] + " " + hour(h) + "   " + count + " requests",
    };
  });
});
function hour(n: number) {
  return String(n).padStart(2, "0") + ":00";
}
const maxHour = Math.max(...hourly.map((r) => r.count));
const scale = Math.ceil(maxHour / 4000) * 4000;

export function createInsights() {
  const [selected, setSelected] = createSignal<number | null>(null),
    [daily, setDaily] = createSignal(false);
  const [hourId, setHourId] = createSignal<number | null>(null);
  function focus(day: number | null, time: number | null = null) {
    setSelected(day);
    setHourId(time);
  }
  function selectDay(id: number) {
    focus(id === selected() ? null : id);
  }
  function selectBar(id: number) {
    if (daily()) selectDay(id);
    else if (id === hourId()) focus(null);
    else focus(Math.floor(id / 24), id);
  }
  return (width: number) => {
    const t = getTheme(),
      day = selected(),
      wide = width >= 840;
    const mixValues = day === null ? totals : traffic[day].values;
    const volume = mixValues[0] + mixValues[1];
    const webShare = Math.round((100 * mixValues[0]) / volume);
    const breakdown = Array.from({ length: 24 }, (_, i) =>
      day === null ? days.reduce((n, _, d) => n + hourly[d * 24 + i].count, 0) : hourly[day * 24 + i].count,
    );
    const peak = Math.max(...breakdown);
    const sideWidth = wide ? Math.min(342, width * 0.31) : undefined;
    const limit = daily() ? 100 : scale / 1000;
    const main = (
      <Surface flex={wide} height={316} gap={10}>
        <Row gap={8}>
          <Text bold size={16}>
            Requests
          </Text>
          <Spacer />
          {["Hourly", "Daily"].map((name, id) => (
            <Button
              key={name}
              scale="sm"
              selected={daily() === !!id}
              onClick={() => {
                setDaily(!!id);
                setHourId(null);
              }}
            >
              {name}
            </Button>
          ))}
        </Row>
        <Row height={40} gap={8}>
          <Text bold size={29}>
            {volume}k
          </Text>
          {day === null ? (
            <Label>this week</Label>
          ) : (
            <Button scale="sm" icon="x" tooltip="Clear" variant="ghost" onClick={() => focus(null)}>
              {width < 500 ? days[day] : traffic[day].label}
            </Button>
          )}
          <Spacer />
          {width >= 500 && [
            <Badge size={12}>Web</Badge>,
            <Badge size={12} color={t.info}>
              Jobs
            </Badge>,
          ]}
        </Row>
        <Row gap={6}>
          <Column height={162} width={26}>
            {[4, 3, 2, 1, 0].map((n) => [
              n !== 4 && <Spacer />,
              <Label size={10}>{n ? (n * limit) / 4 + "k" : "0"}</Label>,
            ])}
          </Column>
          <Column flex>
            <StackedChart
              height={162}
              rows={daily() ? traffic : hourly}
              max={daily() ? 100 : scale}
              selected={daily() ? day : hourId()}
              onSelect={selectBar}
            />
          </Column>
        </Row>
        <Row padding={[daily() ? 0 : 14, 0]}>
          <Column width={32} />
          {days.map((d, i) => [
            daily() && i > 0 && <Spacer />,
            <Label
              key={d}
              height={20}
              flex={!daily()}
              width={daily() ? 32 : undefined}
              center
              color={i === day ? t.accent : t.muted}
              hover={t.control}
              radius={5}
              onClick={() => selectDay(i)}
            >
              {d}
            </Label>,
          ])}
        </Row>
      </Surface>
    );
    const side = (
      <Column width={sideWidth} gap={14}>
        <Surface height={151} padding={16}>
          <Row gap={18}>
            <DonutChart width={105} height={117} values={mixValues} label={volume + "k"} />
            <Column flex gap={12}>
              <Text bold size={15}>
                Request mix
              </Text>
              {["Web", "Jobs"].map((name, i) => (
                <Row key={name}>
                  <Badge size={12} color={i ? t.info : t.accent}>
                    {name}
                  </Badge>
                  <Spacer />
                  <Text bold size={14}>
                    {i ? 100 - webShare : webShare}%
                  </Text>
                </Row>
              ))}
            </Column>
          </Row>
        </Surface>
        <Surface height={151} padding={16}>
          <Row gap={18}>
            <Gauge width={105} height={117} value={72} label="72%" color={t.purple} />
            <Column flex gap={11}>
              <Text bold size={15}>
                Worker pool
              </Text>
              <Row>
                <Label>In use</Label>
                <Spacer />
                <Text size={14} bold>
                  18
                </Text>
              </Row>
              <Row>
                <Label>Available</Label>
                <Spacer />
                <Text size={14} bold>
                  7
                </Text>
              </Row>
            </Column>
          </Row>
        </Surface>
      </Column>
    );
    const map = (
      <Surface flex={wide} gap={14}>
        <Row gap={10}>
          <Text bold size={16}>
            Requests by hour
          </Text>
          <Label>UTC</Label>
          <Spacer />
          {width > 450 && (
            <Label>
              Low
              <Heatmap width={78} height={15} columns={5} values={[0, 0.25, 0.5, 0.75, 1]} />
              High
            </Label>
          )}
        </Row>
        <Column gap={2}>
          {days.map((d, i) => (
            <Row key={d} height={27} gap={8} onClick={() => selectDay(i)} hover={t.control} radius={6}>
              <Label width={30} size={11} color={day === i ? t.accent : t.muted}>
                {d}
              </Label>
              <Heatmap
                flex
                columns={24}
                height={26}
                high={day === null || day === i ? t.accent : mix(t.control, t.accent, 0.32)}
                values={hourly.slice(i * 24, i * 24 + 24).map((row) => row.count / maxHour)}
              />
            </Row>
          ))}
        </Column>
        <Row>
          <Column width={38} />
          {Array.from({ length: 6 }, (_, i) => (
            <Label key={i} flex mono size={10}>
              {hour(i * 4)}
            </Label>
          ))}
        </Row>
      </Surface>
    );
    const profile = (
      <Surface width={sideWidth} gap={12}>
        <Row>
          <Text bold size={16}>
            Peak hour
          </Text>
          <Spacer />
          <Label size={11} mono color={t.purple}>
            {day === null ? "ALL DAYS" : days[day].toUpperCase()}
          </Label>
        </Row>
        <Row gap={7}>
          <Text bold size={31}>
            {hour(breakdown.indexOf(peak))}
          </Text>
          <Label>UTC</Label>
        </Row>
        <Label>{formatCount(peak) + " requests"}</Label>
        <Column height={95}>
          <Sparkline flex values={breakdown.map((v) => v / peak)} variant="Area" color={t.purple} />
        </Column>
        <Row>
          {["00", "06", "12", "18", "23"].map((label, i) => [
            i > 0 && <Spacer />,
            <Label mono size={10}>
              {label}
            </Label>,
          ])}
        </Row>
      </Surface>
    );
    return (
      <ScrollView id="analytics" gap={14}>
        {wide ? (
          <StretchRow gap={14}>
            {main}
            {side}
          </StretchRow>
        ) : (
          [main, side]
        )}
        {wide ? (
          <StretchRow gap={14}>
            {map}
            {profile}
          </StretchRow>
        ) : (
          [map, profile]
        )}
      </ScrollView>
    );
  };
}

const jobs = [
  { task: "Build web assets", icon: "net" },
  { task: "Refresh cache", icon: "disk" },
  { task: "Index documents", icon: "file" },
  { task: "Sync replicas", icon: "refresh" },
  { task: "Process queue", icon: "bolt" },
  { task: "Export metrics", icon: "activity" },
];
const schedule = [0, 1, 0, 0, 2, 0, 1, 0, 0, 0, 1];
const statuses = ["Healthy", "Waiting", "Failed"];
const sizes: Record<string, ControlSize> = { Compact: "sm", Standard: "md", Spacious: "lg" };
const options = (items: string[]) => items.map((label) => ({ label, value: label }));

export function createDataView() {
  const [month, setMonth] = createSignal("2024-02"),
    [date, setDate] = createSignal("2024-02-28");
  const [density, setDensity] = createSignal("Standard"),
    [filter, setFilter] = createSignal<string[]>([]);
  const [checked, setChecked] = createSignal(new Set<Key>()),
    [offset, setOffset] = createSignal(0);
  const [sort, setSort] = createSignal<TableSort>({ column: "start", descending: true });
  const [collapsed, setCollapsed] = createSignal(new Set<Key>());
  const [current, setCurrent] = createSignal(1),
    pageSize = 10;
  return (width: number, region: string, priority: string) => {
    const t = getTheme(),
      gap = t.spacing.lg;
    const tones = [t.accent, t.warning, t.danger];
    const day = Number(date().slice(-2));
    const data = Array.from({ length: 18 }, (_, i) => ({
      id: i + 1,
      ...jobs[i % jobs.length],
      start: String(17 - i).padStart(2, "0") + ":15",
      run: "#" + (8200 - i),
      state: statuses[schedule[(i + day) % schedule.length]],
      duration: 10 + ((i * 27 + day) % 75),
    }));
    const rows = data.filter((row) => !filter().length || filter().includes(row.state));
    const counts = statuses.map((state) => data.filter((row) => row.state === state).length);
    const item = rows.find((row) => row.id === current()) ?? rows[0];
    const controls = (
      <Row gap={8}>
        <DatePicker
          id="run-date"
          month={month()}
          onMonthChange={setMonth}
          min="2024-01-01"
          max="2024-12-31"
          value={date()}
          onChange={(v) => {
            setDate(v);
            setChecked(new Set<Key>());
            setOffset(0);
          }}
        />
        <MultiSelect
          id="run-status"
          items={options(statuses)}
          value={filter()}
          placeholder="All states"
          onChange={(v) => {
            setFilter(v);
            setOffset(0);
          }}
        />
        <Spacer />
        <DropdownMenu
          id="density"
          label={density()}
          value={density()}
          items={options(Object.keys(sizes))}
          onSelect={setDensity}
        />
      </Row>
    );
    const details = (
      <PropertyPanel
        title={item.run + "  " + item.task}
        labelWidth={82}
        collapsed={collapsed()}
        onCollapse={setCollapsed}
        sections={[
          {
            id: "meta",
            title: "Run details",
            items: [
              { label: "Date", value: date() },
              { label: "Time", value: item.start + " UTC" },
              { label: "State", value: item.state },
              { label: "Elapsed", value: item.duration + " ms" },
            ],
          },
          {
            id: "admin",
            title: "Ownership",
            items: [
              { label: "Team", value: "Platform" },
              { label: "Region", value: region },
              { label: "Priority", value: priority },
            ],
          },
        ]}
      />
    );
    const table = (w: number) => (
      <Surface flex padding={0} gap={0}>
        <Row padding={[15, 14]} gap={8}>
          <Text bold size={15}>
            Recent runs
          </Text>
          <Label>{rows.length + " jobs"}</Label>
          <Spacer />
          <Label color={checked().size ? t.accent : t.muted}>{checked().size + " checked"}</Label>
        </Row>
        <DataTable
          id="runs"
          rows={rows}
          width={Math.max(0, w - 2)}
          background={t.panel}
          headerBackground={t.canvas}
          gap={8}
          rowHeight={t.row[sizes[density()]] + 10}
          rowKey={(r) => r.id}
          density={sizes[density()]}
          selected={checked()}
          onSelectionChange={setChecked}
          onRowClick={(r) => setCurrent(r.id)}
          pagination={{ offset: offset(), onChange: setOffset, pageSize }}
          sort={sort()}
          onSort={(s) => {
            setSort(s);
            setOffset(0);
          }}
          columns={[
            {
              id: "task",
              title: "Task",
              grow: 2,
              cell: (r) => (
                <Row gap={8}>
                  <Icon name={r.icon} side={15} color={r.id === item.id ? t.accent : t.muted} />
                  <Text flex bold={r.id === item.id} color={r.id === item.id ? t.accent : t.foreground}>
                    {r.task}
                  </Text>
                </Row>
              ),
              sortBy: (r) => r.task,
            },
            {
              id: "start",
              title: "Time (UTC)",
              hideBelow: 530,
              cell: (r) => (
                <Text mono size={12} color={t.secondary}>
                  {r.start}
                </Text>
              ),
              sortBy: (r) => r.start,
            },
            {
              id: "state",
              title: "State",
              cell: (r) => (
                <Row>
                  <Badge
                    size={12}
                    radius={8}
                    padding={[8, 4]}
                    color={tones[statuses.indexOf(r.state)]}
                    background={mix(t.panel, tones[statuses.indexOf(r.state)], 0.1)}
                  >
                    {r.state}
                  </Badge>
                </Row>
              ),
              sortBy: (r) => r.state,
            },
            {
              id: "time",
              title: "Elapsed",
              cell: (r) => (
                <Row gap={9}>
                  {w > 630 && (
                    <Progress
                      flex
                      height={5}
                      radius={3}
                      value={r.duration / 100}
                      color={t.purple}
                      background={t.control}
                    />
                  )}
                  <Text mono size={12} width={47}>
                    {r.duration + " ms"}
                  </Text>
                </Row>
              ),
              sortBy: (r) => r.duration,
              hideBelow: 360,
            },
          ]}
        />
      </Surface>
    );
    return (
      <Column flex gap={gap}>
        {controls}
        {width < 765 ? (
          <ScrollView id="runs-narrow" gap={gap}>
            <Column height={150 + Math.min(rows.length, pageSize) * (10 + t.row[sizes[density()]])}>
              {table(width)}
            </Column>
            {details}
          </ScrollView>
        ) : (
          <StretchRow flex gap={gap}>
            {table(width - gap - 262)}
            <Constraints width={262}>
              <ScrollView id="job-summary" gap={gap}>
                <Surface padding={14} gap={14}>
                  <Text bold size={15}>
                    Daily summary
                  </Text>
                  <Row gap={14}>
                    <DonutChart
                      width={96}
                      height={96}
                      values={counts}
                      colors={tones}
                      label={
                        <Text size={21} bold>
                          {data.length}
                        </Text>
                      }
                    />
                    <Column flex gap={9}>
                      {statuses.map((state, i) => (
                        <Row key={state}>
                          <Badge size={12} color={tones[i]}>
                            {state}
                          </Badge>
                          <Spacer />
                          <Text mono size={12}>
                            {counts[i]}
                          </Text>
                        </Row>
                      ))}
                    </Column>
                  </Row>
                  <Row gap={4} tooltip="Run state by start time · UTC">
                    {data
                      .slice()
                      .reverse()
                      .map((run) => (
                        <Column
                          key={run.id}
                          height={16}
                          flex
                          radius={3}
                          tooltip={run.start + "   " + run.state}
                          background={tones[statuses.indexOf(run.state)]}
                        />
                      ))}
                  </Row>
                </Surface>
                {details}
              </ScrollView>
            </Constraints>
          </StretchRow>
        )}
      </Column>
    );
  };
}
