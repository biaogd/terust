/** @jsxImportSource @terust/solid */
import { createMemo, Show } from "solid-js";
import {
  render,
  onMount,
  onDisconnect,
  onEscape,
  Row,
  Column,
  StretchRow,
  Text,
  Icon,
  Divider,
  Spacer,
  Button,
  SidebarItem,
  CommandBar,
  PropertyList,
  ScrollView,
  VerticalSplit,
  DataTable,
  TerminalTabs,
  Badge,
  AreaChart,
  palette,
  getTheme,
  JsonViewer,
  type Element,
} from "@terust/solid";
import { Manager } from "./manager";
import { pages, pageSize, name, running, startable, rowKey, type Item, type Detail } from "./docker";

const icons = { Containers: "cube", Images: "layers", Volumes: "disk", Networks: "net" };
const headings = {
  Containers: ["Name", "Image", "Status", "Ports"],
  Images: ["Repository", "Tag", "Size", "Image ID"],
  Volumes: ["Name", "Driver", "Scope", "Mount point"],
  Networks: ["Name", "Driver", "Scope", "Network ID"],
};
const m = new Manager();
const SideRule = () => <Column width={1} background={palette.border} />;
function Navigation(p: { target: string; compact: boolean }) {
  const logo = <Icon name="plugin-logo" side={34} color={palette.info} />;
  return (
    <Column width={p.compact ? 60 : 198} background={palette.panel} padding={[12, 20]} gap={6}>
      {p.compact
        ? logo
        : [
            <Row gap={8}>
              {logo}
              <Text bold size={21}>
                Docker
              </Text>
            </Row>,
            <Column height={8} />,
            <Row gap={8} height={38} background={palette.control} padding={[10, 0]} radius={8}>
              <Icon name="server" color={palette.accent} />
              <Text flex size={13} tooltip={p.target}>
                {p.target}
              </Text>
            </Row>,
          ]}
      <Column height={16} />
      {pages.map((page) => (
        <SidebarItem
          key={page}
          selected={page === m.page()}
          icon={icons[page]}
          tooltip={p.compact ? page : undefined}
          onClick={() => m.navigate(page)}
        >
          {!p.compact && page}
        </SidebarItem>
      ))}
      {!p.compact && [
        <Spacer />,
        <Divider />,
        <Row gap={8} padding={[8, 6]}>
          <Icon name="shell" color={palette.accent} />
          <Text size={getTheme().font.caption} color={palette.muted}>
            {m.sudo() ? "SSH · sudo docker" : "SSH session"}
          </Text>
        </Row>,
      ]}
    </Column>
  );
}
function Resources(p: { w: number }) {
  const containers = () => m.page() === "Containers";
  const horizontal = () => (p.w < 560 ? 12 : 20);
  const searchWidth = () => Math.min(255, Math.max(125, p.w * 0.31));
  const counts = createMemo(() => {
    const all = m.items().length,
      count = m.live().size;
    return [all, count, all - count];
  });
  const empty = createMemo(() =>
    m.error()
      ? ["Cannot load resources", "Check the Docker CLI and permissions for this SSH user."]
      : m.pending()
        ? ["Reading remote Docker…", ""]
        : m.items().length
          ? ["No matches", "Clear the search or select All."]
          : ["No resources found", "Refresh to check again."],
  );
  return (
    <Column flex>
      <Column gap={16} padding={[horizontal(), 18]}>
        <CommandBar
          title={m.page()}
          titleSize={21}
          search={{ width: searchWidth(), id: "filter", value: m.query(), onChange: (q) => m.search(q) }}
        >
          <Button icon="refresh" tooltip="Refresh" onClick={() => m.refresh()} />
        </CommandBar>
        {m.page() === "Containers" && (
          <Row gap={4}>
            {["All", "Running", "Other"].map((label, i) => (
              <Button
                height={29}
                background={i === m.filter() ? palette.control : palette.canvas}
                color={i === m.filter() ? palette.foreground : palette.muted}
                onClick={() => m.setFilter(i)}
              >
                {label + "   " + counts()[i]}
              </Button>
            ))}
          </Row>
        )}
      </Column>
      <DataTable
        id="resources"
        width={p.w}
        rows={m.visible()}
        rowKey={(item) => rowKey(m.page(), item)}
        rowHeight={66}
        divided
        padding={horizontal()}
        gap={9}
        selected={containers() ? m.selected() : undefined}
        onRowClick={containers() ? (item) => m.select(item.ID) : undefined}
        sort={{ column: "name", descending: m.reverse() }}
        onSort={(s) => m.reverse.set(s.descending)}
        columns={[
          {
            id: "name",
            title: headings[m.page()][0],
            sortBy: "manual",
            grow: 1.55,
            cell: (item) => (
              <Row gap={9}>
                <Icon name={icons[m.page()]} side={20} color={palette.info} />
                <Column gap={3} flex>
                  <Text bold size={14}>
                    {name(item)}
                  </Text>
                  <Text size={11} color={palette.muted}>
                    {(containers() ? item.Status : item.CreatedSince) ?? ""}
                  </Text>
                </Column>
              </Row>
            ),
          },
          {
            id: "type",
            title: headings[m.page()][1],
            hideBelow: 520,
            grow: 1.2,
            cell: (item) => (
              <Text color={palette.secondary}>
                {(containers() ? item.Image : m.page() === "Images" ? item.Tag : item.Driver) ?? ""}
              </Text>
            ),
          },
          {
            id: "status",
            title: headings[m.page()][2],
            width: 100,
            cell: (item) =>
              containers() ? (
                <Text color={running(item) ? palette.accent : palette.muted}>● {item.State || "—"}</Text>
              ) : (
                <Text color={palette.secondary}>
                  {(m.page() === "Images" ? item.Size : item.Scope) ?? ""}
                </Text>
              ),
          },
          {
            id: "extra",
            title: headings[m.page()][3],
            hideBelow: 670,
            cell: (item) => (
              <Text
                color={containers() ? palette.info : palette.secondary}
                size={containers() ? 12 : 13}
                mono={m.page() === "Images" || m.page() === "Networks"}
              >
                {(containers() ? item.Ports : m.page() === "Volumes" ? item.Mountpoint : item.ID) ?? ""}
              </Text>
            ),
          },
        ]}
        empty={[
          <Icon name="plugin-logo" side={48} color={palette.info} />,
          <Text bold size={17}>
            {empty()[0]}
          </Text>,
          <Text size={getTheme().font.caption} color={palette.muted}>
            {empty()[1]}
          </Text>,
          <Button icon="refresh" onClick={() => m.refresh()}>
            Refresh
          </Button>,
        ]}
        notice={
          m.error() && (
            <Text wrap padding={[horizontal(), 10]} size={12} color={palette.danger}>
              {m.error()}
            </Text>
          )
        }
        pagination={{
          offset: m.offset(),
          pageSize,
          onChange: m.offset.set,
          status: (
            <Badge>
              {m.pending() === "stats"
                ? "Sampling…"
                : m.pending()
                  ? "Working…"
                  : m.sudo()
                    ? "SSH · sudo"
                    : "SSH"}
            </Badge>
          ),
        }}
      />
    </Column>
  );
}
function Metric({
  label,
  value,
  color,
  values,
}: {
  label: string;
  value: string;
  color: number;
  values: number[];
}) {
  return (
    <Column gap={7}>
      <Row>
        <Text size={getTheme().font.caption} color={palette.muted} flex>
          {label}
        </Text>
        <Text color={color} bold>
          {value}
        </Text>
      </Row>
      {values.length > 1 && <AreaChart height={58} values={values} color={color} />}
    </Column>
  );
}
function Overview({ item }: { item: Item }) {
  const data = () => m.stats().get(item.ID);
  return (
    <ScrollView id="overview" gap={13}>
      <PropertyList
        labelWidth={70}
        gap={13}
        items={[
          { label: "Status", value: item.Status },
          { label: "Image", value: item.Image },
          { label: "Ports", value: item.Ports },
          { label: "Network", value: item.Networks },
        ]}
      />
      <Divider />
      {running(item) && [
        <Row>
          <Text bold flex>
            Resource usage
          </Text>
          <Button icon="activity" onClick={() => m.sample()}>
            Sample
          </Button>
        </Row>,
        data() ? (
          [
            <Metric
              label="CPU usage"
              value={data()!.cpu}
              values={data()!.cpuHistory}
              color={palette.accent}
            />,
            <Metric label="Memory" value={data()!.memory} values={data()!.memHistory} color={palette.info} />,
            <Text size={getTheme().font.caption} color={palette.muted}>
              {data()!.cpuHistory.length + " samples · refresh to add a point"}
            </Text>,
          ]
        ) : (
          <Text size={getTheme().font.caption} color={palette.muted}>
            No sample yet
          </Text>
        ),
      ]}
      <Button icon="file" onClick={() => m.show("Logs", item.ID)}>
        View logs
      </Button>
    </ScrollView>
  );
}
function Inspector(p: { item: Item; width: number }) {
  const item = p.item,
    id = item.ID;
  const tabs: Detail[] = ["Overview", "Logs", "Inspect"];
  return (
    <Column width={p.width} gap={19} padding={[18, 19]} background={palette.panel}>
      <Row gap={10}>
        <Icon name="cube" side={30} color={palette.info} />
        <Column flex gap={4}>
          <Text bold size={16} wrap>
            {item.Names}
          </Text>
          <Row gap={7}>
            <Text size={getTheme().font.caption} color={palette.muted} mono>
              {id.slice(0, 12)}
            </Text>
            <Icon
              name="copy"
              side={14}
              color={palette.muted}
              tooltip="Copy container ID"
              copy={id}
              onClick={() => {}}
            />
          </Row>
        </Column>
        <Button icon="x" background={palette.panel} tooltip="Hide details" onClick={() => m.select("")} />
      </Row>
      {running(item) ? (
        <Column gap={8}>
          <Row gap={8}>
            <Button
              icon="shell"
              flex
              background={palette.info}
              color={palette.canvas}
              onClick={() => m.open("sh", id)}
            >
              Terminal
            </Button>
            <Button onClick={() => m.open("bash", id)}>Bash</Button>
          </Row>
          <Row gap={8}>
            <Button icon="stop" flex onClick={() => m.control("Stop", id)}>
              Stop
            </Button>
            <Button icon="refresh" flex onClick={() => m.control("Restart", id)}>
              Restart
            </Button>
          </Row>
        </Column>
      ) : startable(item) ? (
        <Button icon="play" onClick={() => m.control("Start", id)}>
          Start
        </Button>
      ) : (
        <Text size={getTheme().font.caption} color={palette.muted}>
          No actions for this state
        </Text>
      )}
      <Row gap={19}>
        {tabs.map((t) => (
          <Column gap={8} onClick={() => m.show(t, id)}>
            <Text bold size={13} color={t === m.detail() ? palette.accent : palette.muted}>
              {t}
            </Text>
            <Column height={2} background={t === m.detail() ? palette.accent : palette.panel} />
          </Column>
        ))}
      </Row>
      {m.detail() === "Overview" ? (
        <Overview item={item} />
      ) : (
        <Column flex gap={10}>
          <Row>
            <Text bold flex>
              {m.detail() === "Logs" ? "Last 100 log lines" : "Container metadata"}
            </Text>
            <Button icon="refresh" onClick={() => m.show(m.detail(), id)} />
          </Row>
          {m.detail() === "Inspect" && m.metadata() !== undefined ? (
            <JsonViewer id="inspect" state={m.viewer} value={m.metadata()} />
          ) : m.output().length ? (
            <ScrollView id="log-view" gap={6}>
              {m.output().map((s) => (
                <Text wrap mono size={12} color={palette.secondary}>
                  {s}
                </Text>
              ))}
            </ScrollView>
          ) : (
            <Text size={getTheme().font.caption} color={palette.muted}>
              {m.pending() ? "Loading…" : "No output"}
            </Text>
          )}
        </Column>
      )}
    </Column>
  );
}
function shells(main: Element, height: number) {
  const tabs = m.tabs(),
    collapsed = m.collapsed(),
    selected = m.active();
  if (!tabs.length) return <Column flex>{main}</Column>;
  const bottom = (
    <TerminalTabs
      id="shell-tabs"
      tabs={tabs}
      active={selected}
      collapsed={collapsed}
      onSelect={(id) => m.activate(id)}
      onClose={(id, error) => m.close(id, error)}
      onCollapse={m.collapsed.set}
    />
  );
  return collapsed ? (
    <Column flex>
      {main}
      {bottom}
    </Column>
  ) : (
    <VerticalSplit id="docker-shells" initial={Math.max(330, height * 0.59)} minTop={330} minBottom={150}>
      {main}
      {bottom}
    </VerticalSplit>
  );
}

render((ctx) => {
  onMount(ctx.syncTheme);
  onMount(() => m.refresh());
  onEscape(() => m.select(""));
  onDisconnect(() => m.disconnect());
  const compact = () => ctx.size().width < 1110;
  const inspectorWidth = () => (ctx.size().width < 1180 ? 315 : 355);
  const tableWidth = () =>
    ctx.size().width - (compact() ? 60 : 198) - (m.current() ? inspectorWidth() + 2 : 1);
  const body = () => (
    <StretchRow flex background={palette.canvas} color={palette.foreground}>
      <Navigation target={ctx.target} compact={compact()} />
      <SideRule />
      <Resources w={tableWidth()} />
      <Show when={m.current()} keyed>
        {(item) => [<SideRule />, <Inspector item={item} width={inspectorWidth()} />]}
      </Show>
    </StretchRow>
  );
  return () =>
    ctx.connected() ? (
      shells(body(), ctx.size().height)
    ) : (
      <Column flex center background={palette.canvas} color={palette.foreground}>
        SSH session closed. Reopen Docker from a connected terminal.
      </Column>
    );
});
