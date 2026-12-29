/** @jsxImportSource @terust/solid */
import { createSignal } from "solid-js";
import {
  Badge,
  Column,
  Divider,
  Icon,
  LogViewer,
  Heatmap,
  Pagination,
  ResponsiveSplit,
  Row,
  Spacer,
  Text,
  TreeView,
  getTheme,
  type Key,
} from "@terust/solid";
import { services } from "./overview";
import { Label, Surface, Tile, mix } from "./workspace";

const events = {
  Web: ["GET /health   200", "GET /api/products   200", "POST /api/session   201", "GET /api/cart   200"],
  Worker: ["Dequeued export", "Indexed 24 objects", "Flushed analytics", "Committed batch"],
  Cache: ["Client connected", "GET session   HIT", "SET session   OK", "Expired 2 keys"],
};

export function createExplorer() {
  const [expanded, setExpanded] = createSignal(new Set<Key>(["services"]));
  const [active, setActive] = createSignal<Key>("Web"),
    [page, setPage] = createSignal(1);
  return (width: number) => {
    const t = getTheme();
    const service = services.find((s) => s.name === active())!;
    const color = t[service.tone];
    const wide = width >= 900;
    const load = Array.from({ length: service.replicas * 36 }, (_, i) => {
      const replica = Math.floor(i / 36);
      const time = i % 36;
      return 0.45 + 0.25 * Math.sin(time * 0.3 + replica * 0.7 + service.latency) + 0.28 * Math.cos(i * 1.37);
    }).map((value) => Math.max(0, value));
    const lines = Array.from({ length: 16 }, (_, index) => {
      const second = 16 * (page() - 1) + index;
      const event = events[service.name][index % 4];
      return "10:59:" + String(second).padStart(2, "0") + "    " + service.runtime + "    " + event;
    });
    return (
      <ResponsiveSplit id="split" width={width} initial={206} top={212} max={280}>
        <Column flex padding={10} gap={10} background={t.panel} radius={t.radius.lg}>
          <Label padding={[10, 6]} mono size={11}>
            WORKSPACE
          </Label>
          <TreeView
            id="service-tree"
            expanded={expanded()}
            onExpand={setExpanded}
            nodes={[
              {
                id: "services",
                label: "Services",
                children: services.map((s) => ({
                  id: s.name,
                  label: s.name,
                  trailing: <Icon name={s.icon} color={t[s.tone]} side={14} />,
                })),
              },
            ]}
            selected={active()}
            onSelect={({ id }) => {
              setActive(id);
              setPage(1);
            }}
          />
        </Column>
        <Column flex padding={width < t.breakpoint.compact ? [0, 12] : [16, 0]} gap={14}>
          <Surface gap={14} padding={16} background={mix(t.panel, color, 0.035)}>
            <Row gap={12}>
              <Tile icon={service.icon} color={color} side={35} />
              <Text bold size={17}>
                {service.name}
              </Text>
              <Label mono>{service.runtime}</Label>
              <Spacer />
              <Badge size={12}>Running</Badge>
            </Row>
            <Divider background={t.control} />
            <Row gap={10}>
              {[
                ["Replicas", service.replicas],
                ["Requests", service.requests + " /s"],
                ["Latency", service.latency + " ms"],
              ].map(([k, v]) => (
                <Column key={k} flex gap={3}>
                  <Label>{k}</Label>
                  <Text size={wide ? 21 : 16} bold>
                    {v}
                  </Text>
                </Column>
              ))}
              {wide && (
                <Column flex gap={4}>
                  <Label size={11}>Replica load</Label>
                  <Column height={46} tooltip="One row per replica · last 36 samples">
                    <Heatmap flex columns={36} values={load} high={color} />
                  </Column>
                </Column>
              )}
            </Row>
          </Surface>
          <Surface flex gap={12} padding={16}>
            <Row gap={8}>
              <Icon name="cli" side={16} color={color} />
              <Text flex size={14} bold>
                {"Sample stream · " + service.name}
              </Text>
              <Label mono>{String(16 * (page() - 1) + 1) + "–" + String(16 * page()) + "   UTC"}</Label>
            </Row>
            <Column flex background={t.canvas} radius={t.radius.md} padding={14} color={t.secondary}>
              <LogViewer id="logs" lines={lines} />
            </Column>
            <Row>
              <Label>48 events</Label>
              <Spacer />
              <Pagination page={page()} pages={3} onChange={setPage} />
            </Row>
          </Surface>
        </Column>
      </ResponsiveSplit>
    );
  };
}
