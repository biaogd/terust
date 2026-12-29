/** @jsxImportSource @terust/ui */
import {
  Row,
  Spacer,
  Column,
  Text,
  Icon,
  Input,
  VirtualList,
  Popup,
  TableCell,
  Spinner,
  AreaChart,
  Sparkline,
  type ChartVariant,
  type InputProps,
} from "./primitives";
import { children, type Props, type Child, type Key } from "./jsx-runtime";

import { controlStyle, getTheme, palette, type ControlSize } from "./theme";
export const Caption = (p: Props) => <Row size={getTheme().font.caption} color={palette.muted} {...p} />;
export const Card = (p: Props) => (
  <Column
    padding={[getTheme().spacing.xl, getTheme().spacing.lg]}
    radius={getTheme().radius.lg}
    gap={getTheme().spacing.md}
    color={palette.foreground}
    background={palette.panel}
    border={palette.border}
    {...p}
  />
);
export const Divider = (p: Props) => <Column height={1} background={palette.border} {...p} />;
export const Tooltip = ({ label, ...p }: Props & { label: string }) => <Row tooltip={label} {...p} />;
type ButtonProps = Props & {
  icon?: string;
  disabled?: boolean;
  scale?: ControlSize;
  selected?: boolean;
  variant?: "primary" | "secondary" | "danger" | "ghost";
};
export function Button({ icon, disabled, variant, children, scale, selected, ...p }: ButtonProps) {
  const metrics = controlStyle(scale, selected ? "selected" : "default");
  const fill = variant === "primary" ? palette.accent : variant === "danger" ? palette.danger : undefined;
  const inactive: Props = disabled
    ? {
        onClick: undefined,
        onContextMenu: undefined,
        hover: undefined,
        color: palette.muted,
        background: palette.control,
        copy: undefined,
      }
    : {};
  return (
    <Row
      center
      {...metrics}
      background={fill ?? (variant === "ghost" && !selected ? undefined : metrics.background)}
      hover={fill ?? palette.hover}
      color={fill ? palette.canvas : metrics.color}
      {...p}
      {...inactive}
    >
      {icon && <Icon name={icon} side={metrics.size + 2} />}
      {children}
    </Row>
  );
}
export const Badge = ({ children, color = palette.accent, ...p }: Props) => (
  <Row center gap={7} color={color} size={getTheme().font.body} {...p}>
    <Column width={7} height={7} radius={4} background={color} />
    {children}
  </Row>
);
export const SidebarItem = ({ selected, ...p }: ButtonProps & { selected?: boolean }) => (
  <Button
    height={getTheme().controlHeight.lg}
    background={selected ? palette.selected : palette.panel}
    color={selected ? palette.accent : palette.muted}
    {...p}
  />
);
export const TreeItem = ({
  depth = 0,
  expanded,
  children,
  ...p
}: ButtonProps & { depth?: number; expanded?: boolean }) => (
  <SidebarItem padding={[10 + depth * 14, 0]} {...p}>
    {expanded == null ? null : expanded ? "▾" : "▸"}
    {children}
  </SidebarItem>
);
// Size the whole control. A flex input inside an auto-width row can shrink
// to one character even when the enclosing toolbar has room.
export const Search = ({ width, height = getTheme().controlHeight.md, flex, ...p }: InputProps) => (
  <Row
    width={width ?? (flex ? undefined : 166)}
    flex={flex}
    height={height}
    gap={getTheme().spacing.sm}
    radius={getTheme().radius.md}
    border={palette.border}
    padding={[getTheme().spacing.md, 0]}
  >
    <Icon name="search" color={palette.muted} />
    <Input placeholder="Search" flex {...p} />
  </Row>
);
export function CommandBar({
  title,
  titleSize = getTheme().font.heading,
  summary,
  search,
  children,
  ...p
}: Props & {
  title: string;
  titleSize?: number;
  summary?: Child;
  search?: InputProps;
}) {
  return (
    <Row gap={getTheme().spacing.sm} {...p}>
      <Text bold size={titleSize}>
        {title}
      </Text>
      {summary}
      <Spacer />
      {search && <Search {...search} />}
      {children}
    </Row>
  );
}
export type Property = { label: string; value: Child };
export function PropertyList({
  items,
  labelWidth,
  rowHeight,
  empty = "—",
  ...p
}: Omit<Props, "children"> & {
  items: readonly Property[];
  labelWidth?: number;
  rowHeight?: number;
  empty?: string;
}) {
  return (
    <Column gap={6} {...p}>
      {items.map(({ label, value }) => (
        <Row gap={getTheme().spacing.sm} height={rowHeight}>
          <Text
            color={palette.muted}
            size={getTheme().font.caption}
            flex={labelWidth == null}
            width={labelWidth}
          >
            {label}
          </Text>
          {typeof value === "object" && value != null ? (
            value
          ) : (
            <Text flex={labelWidth != null} wrap size={getTheme().font.body}>
              {value == null || value === "" ? empty : String(value)}
            </Text>
          )}
        </Row>
      ))}
    </Column>
  );
}
export const Field = ({
  label,
  error,
  hint,
  children,
  ...p
}: Props & { label: string; error?: string; hint?: string }) => (
  <Column gap={6} {...p}>
    <Caption>{label}</Caption>
    {children}
    {(error || hint) && (
      <Text wrap size={getTheme().font.caption} color={error ? palette.danger : palette.muted}>
        {error || hint}
      </Text>
    )}
  </Column>
);
type Toggle = Props & { checked: boolean; disabled?: boolean; onChange: (checked: boolean) => unknown };
function choice(glyph: string, { checked, disabled, onChange, children, ...p }: Toggle) {
  return (
    <Row center gap={getTheme().spacing.sm} color={disabled ? palette.muted : palette.foreground}
      {...p} onClick={disabled ? undefined : () => onChange(!checked)}>
      <Text color={!disabled && checked ? palette.accent : palette.muted}>{glyph}</Text>
      {children}
    </Row>
  );
}
export const Checkbox = (p: Toggle) => choice(p.checked ? "☑" : "☐", p);
export const Radio = (p: Toggle) => choice(p.checked ? "◉" : "○", { ...p, onChange: () => p.onChange(true) });
export const Switch = ({ checked, disabled, onChange, children, ...p }: Toggle) => (
  <Row center gap={getTheme().spacing.sm} color={disabled ? palette.muted : palette.foreground}
    {...p} onClick={disabled ? undefined : () => onChange(!checked)}>
    <Row
      background={checked && !disabled ? palette.accent : palette.control}
      padding={3}
      radius={10}
      width={34}
      height={20}
    >
      {checked && <Column flex />}
      <Column width={14} height={14} radius={7} background={checked && !disabled ? palette.canvas : palette.muted} />
    </Row>
    {children}
  </Row>
);
type Options = Props & { items: string[]; value: string; onChange: (v: string) => unknown };
export const Tabs = ({ items, value, onChange, scale, ...p }: Options & { scale?: ControlSize }) => (
  <Row gap={getTheme().spacing.xs} {...p}>
    {items.map((item) => (
      <Button
        key={item}
        scale={scale}
        background={item === value ? palette.selected : palette.panel}
        color={item === value ? palette.accent : palette.muted}
        onClick={() => onChange(item)}
      >
        {item}
      </Button>
    ))}
  </Row>
);
export const Breadcrumbs = ({
  items,
  onSelect,
  ...p
}: Props & { items: string[]; onSelect: (index: number) => unknown }) => (
  <Row gap={getTheme().spacing.xs} {...p}>
    {items.map((item, i) => [
      i > 0 && "›",
      <Button variant="ghost" onClick={() => onSelect(i)}>
        {item}
      </Button>,
    ])}
  </Row>
);
export const Menu = ({
  items,
  ...p
}: Props & { items: { label: string; onClick: () => unknown; disabled?: boolean }[] }) => (
  <Card padding={6} gap={2} {...p}>
    {items.map(({ label, ...b }) => (
      <Button variant="ghost" {...b}>
        {label}
      </Button>
    ))}
  </Card>
);
export const Select = ({ id, items, value, onChange, ...p }: Options & { id: string }) => (
  <Popup id={id} {...p}>
    <Button>{value} ▾</Button>
    <Menu items={items.map((label) => ({ label, onClick: () => onChange(label) }))} />
  </Popup>
);
export const Loading = ({ children, ...p }: Props) => (
  <Row gap={getTheme().spacing.sm} center {...p}>
    <Spinner />
    {children}
  </Row>
);
export const EmptyState = ({
  icon,
  title,
  hint,
  ...p
}: Props & { icon?: string; title: string; hint: string }) => (
  <Column gap={getTheme().spacing.sm} center {...p}>
    {icon && <Icon name={icon} side={32} />}
    <Text bold>{title}</Text>
    <Caption>{hint}</Caption>
  </Column>
);
export const Toast = ({ children, onDismiss, ...p }: Props & { onDismiss: () => unknown }) => (
  <Row gap={14} padding={10} background={palette.control} radius={getTheme().radius.md} {...p}>
    {children}
    <Button onClick={onDismiss}>×</Button>
  </Row>
);
export const Dialog = ({ children, ...p }: Props) => (
  <Column flex center style={{ background: palette.overlay }} {...p}>
    <Card>{children}</Card>
  </Column>
);
export const Confirm = ({
  children,
  onCancel,
  onConfirm,
  ...p
}: Props & { onCancel: () => unknown; onConfirm: () => unknown }) => (
  <Dialog {...p}>
    {children}
    <Row gap={getTheme().spacing.sm}>
      <Button onClick={onCancel}>Cancel</Button>
      <Button variant="primary" onClick={onConfirm}>
        Confirm
      </Button>
    </Row>
  </Dialog>
);
export const Pagination = ({
  page,
  pages,
  onChange,
  ...p
}: Props & { page: number; pages: number; onChange: (p: number) => unknown }) => (
  <Row center gap={getTheme().spacing.sm} {...p}>
    <Button disabled={page <= 1} onClick={() => onChange(page - 1)}>
      ‹
    </Button>
    {page} / {pages}
    <Button disabled={page >= pages} onClick={() => onChange(page + 1)}>
      ›
    </Button>
  </Row>
);
export const LogViewer = ({ lines, id, ...p }: Props & { lines: string[]; id: string }) => (
  <VirtualList id={id} rowHeight={20} mono size={getTheme().font.caption} {...p}>
    {lines.map((s) => (
      <Text height={20}>{s}</Text>
    ))}
  </VirtualList>
);
export const Metric = ({
  label,
  reading,
  values,
  variant,
  color = palette.accent,
  ...p
}: Props & { label: string; reading: string; values: number[]; variant?: Exclude<ChartVariant, "StackedBar"> }) => (
  <Card {...p}>
    <Caption>{label}</Caption>
    <Text bold size={getTheme().font.metric}>
      {reading}
    </Text>
    {variant
      ? <Sparkline variant={variant} color={color} values={values} height={40} />
      : <AreaChart color={color} values={values} height={40} />}
  </Card>
);
export function Grid({ columns, gap = 8, children: items, ...p }: Props & { columns: number }) {
  if (!Number.isInteger(columns) || columns < 1 || columns > 256) throw Error("Invalid grid columns");
  const cells = children(items);
  const rows = Array.from({ length: Math.ceil(cells.length / columns) }, (_, i) => (
    <Row gap={gap}>
      {Array.from({ length: columns }, (_, j) => (
        <Column flex>{cells[i * columns + j]}</Column>
      ))}
    </Row>
  ));
  return (
    <Column gap={gap} {...p}>
      {rows}
    </Column>
  );
}
export type TableColumn<T> = { title: string; width?: number; cell: (row: T) => Child };
export function Table<T>({
  id,
  rows,
  columns,
  rowKey,
  rowHeight = 36,
  resizable = true,
  ...p
}: Props & {
  id: string;
  rows: T[];
  columns: TableColumn<T>[];
  rowKey: (row: T) => Key;
  rowHeight?: number;
  resizable?: boolean;
}) {
  function line(header: boolean, row?: T) {
    return columns.map(({ width, title, cell }, i) => {
      const body = header ? title : cell(row!);
      return resizable && i > 0 && width ? (
        <TableCell table={id} column={i} width={width} header={header}>
          <Row>{body}</Row>
        </TableCell>
      ) : (
        <Row width={width} flex={!width}>
          {body}
        </Row>
      );
    });
  }
  return (
    <Column flex {...p}>
      <Row height={36} background={palette.control} color={palette.muted}>
        {line(true)}
      </Row>
      <VirtualList id={id} rowHeight={rowHeight}>
        {rows.map((row) => (
          <Row key={rowKey(row)} height={rowHeight}>
            {line(false, row)}
          </Row>
        ))}
      </VirtualList>
    </Column>
  );
}
