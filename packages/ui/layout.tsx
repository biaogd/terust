/** @jsxImportSource @terust/ui */
import { Column, Row, StretchRow, Stack, ScrollView, Text, SplitPane, VerticalSplit } from "./primitives";
import { Button, Divider } from "./components";
import { children, node, type Child, type Element, type Props } from "./jsx-runtime";
import { getTheme } from "./theme";

export const TITLEBAR_HEIGHT = 42;
/** Use as the root with titlebar_actions = true. The host supplies the title and drag region. */
export function WindowFrame({
  actions, children, ...frame
}: Pick<Props, "width" | "height" | "background" | "color" | "children"> & { actions: Child }) {
  return (
    <Column {...frame}>
      <Row height={TITLEBAR_HEIGHT} padding={[12, 0]} gap={10}>{actions}</Row>
      {children}
    </Column>
  );
}

export function Constraints({
  minWidth = 0, maxWidth = 16384, minHeight = 0, maxHeight = 16384, ...p
}: Props & { minWidth?: number; maxWidth?: number; minHeight?: number; maxHeight?: number }) {
  for (const [min, max] of [[minWidth, maxWidth], [minHeight, maxHeight]]) {
    if (!(min >= 0 && min <= max && max <= 16384)) throw Error("Invalid size constraints");
  }
  return node({ Constraints: {
    min_width: minWidth, max_width: maxWidth, min_height: minHeight, max_height: maxHeight,
  } }, p);
}

export function breakpoint(width: number) {
  if (!Number.isFinite(width) || width < 0) throw Error("Invalid responsive width");
  const { compact, wide } = getTheme().breakpoint;
  return width < compact ? "compact" : width < wide ? "regular" : "wide";
}

// Lazy branches keep inactive inputs and callbacks out of the protocol tree.
export function Responsive({ width, compact, regular, wide }: {
  width: number;
  compact: () => Element;
  regular: () => Element;
  wide?: () => Element;
}) {
  const mode = breakpoint(width);
  return mode === "compact" ? compact() : mode === "wide" && wide ? wide() : regular();
}

export function ResponsiveSplit({
  id, width, stackBelow = getTheme().breakpoint.compact, initial = 220,
  min = 140, max = 400, top = 150, minTop = 80, minBottom = 110, children: content,
}: {
  id: string; width: number; stackBelow?: number; children: Child;
  initial?: number; min?: number; max?: number; top?: number; minTop?: number; minBottom?: number;
}) {
  const panes = children(content);
  if (panes.length !== 2 || !/^[A-Za-z0-9-]{1,62}$/.test(id) || !Number.isFinite(width) || width < 0 ||
      !Number.isFinite(stackBelow) || stackBelow < 0 ||
      !(min >= 1 && min <= initial && initial <= max && max <= 16384) ||
      !(minTop >= 1 && minTop <= top && top <= 16384 && minBottom >= 1 && minBottom <= 16384))
    throw Error("Invalid responsive split panes");
  if (width < stackBelow || width < min * 2)
    return <VerticalSplit id={id + "-v"} initial={top} minTop={minTop} minBottom={minBottom}>{panes}</VerticalSplit>;
  const limit = Math.min(max, width - min);
  return <SplitPane id={id + "-h"} initial={Math.min(initial, limit)} min={min} max={limit}>{panes}</SplitPane>;
}

export type DrawerProps = {
  id: string;
  open: boolean;
  title: string;
  side?: "left" | "right";
  width?: number;
  onClose: () => unknown;
  children: Child;
  panel: Child;
  footer?: Child;
};
// Keep the base layer at the same path across open and close. The native
// stack occludes it, while only the exposed backdrop is a dismissal target.
export function Drawer({
  id,
  open,
  title,
  side = "right",
  width = 360,
  onClose,
  children: body,
  panel,
  footer,
}: DrawerProps) {
  const t = getTheme();
  const base = (
    <Column key="body" flex>
      {body}
    </Column>
  );
  if (!open) return <Stack>{base}</Stack>;
  const backdrop = <Column key="shade" flex onClick={() => onClose()} />;
  return (
    <Stack>
      {base}
      <StretchRow key="overlay" flex style={{ background: t.overlay }}>
        {side === "right" && backdrop}
        <Column key="panel" width={width} background={t.panel} color={t.foreground} border={t.border}>
          <Row padding={t.spacing.lg} gap={t.spacing.sm}>
            <Text flex bold size={t.font.heading}>
              {title}
            </Text>
            <Button icon="x" tooltip="Close drawer" variant="ghost" onClick={() => onClose()} />
          </Row>
          <Divider />
          <ScrollView id={id} gap={t.spacing.md} padding={t.spacing.lg}>
            {panel}
          </ScrollView>
          {footer != null && [
            <Divider />,
            <Row padding={t.spacing.md} gap={t.spacing.sm}>
              {footer}
            </Row>,
          ]}
        </Column>
        {side === "left" && backdrop}
      </StretchRow>
    </Stack>
  );
}

export type DashboardProps = {
  width: number;
  minColumnWidth?: number;
  maxColumns?: number;
  gap?: number;
  spans?: Readonly<Record<string, number>>;
  rowHeight?: number;
  children: Child;
};

export function Dashboard({
  width,
  minColumnWidth = 200,
  maxColumns = 4,
  gap = getTheme().spacing.md,
  spans,
  rowHeight,
  children: items,
}: DashboardProps) {
  if (
    !Number.isFinite(width) ||
    width < 0 ||
    !Number.isFinite(gap) ||
    gap < 0 ||
    !Number.isFinite(minColumnWidth) ||
    minColumnWidth <= 0 ||
    !Number.isInteger(maxColumns) ||
    maxColumns < 1 ||
    (rowHeight != null && (!Number.isFinite(rowHeight) || rowHeight <= 0))
  )
    throw Error("Invalid dashboard dimensions");
  const count = Math.max(1, Math.min(maxColumns, Math.floor((width + gap) / (minColumnWidth + gap))));
  const unit = (width - (count - 1) * gap) / count;
  const rows: Element[][] = [];
  let used = 0;
  for (const item of children(items)) {
    const requested = item.key != null && spans && Object.hasOwn(spans, item.key) ? spans[item.key] : 1;
    if (!Number.isInteger(requested) || requested < 1) throw Error("Invalid dashboard span");
    const span = Math.min(count, requested);
    if (!rows.length || used + span > count) {
      rows.push([]);
      used = 0;
    }
    rows[rows.length - 1].push({
      ...item,
      style: { ...item.style, flex: false, width: unit * span + gap * (span - 1) },
    });
    used += span;
  }
  return (
    <Column gap={gap} width={width}>
      {rows.map((row) => (
        <StretchRow height={rowHeight} gap={gap}>
          {row}
        </StretchRow>
      ))}
    </Column>
  );
}
