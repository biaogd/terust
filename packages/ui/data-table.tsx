/** @jsxImportSource @terust/ui */
import { Button, Divider } from "./components";
import { getTheme, palette, type ControlSize } from "./theme";
import { Column, Row, Text, VirtualList } from "./primitives";
import type { Child, Key, Element } from "./jsx-runtime";

type Scalar = string | number | null | undefined;
export type TableSort = { column: string; descending: boolean };
export type DataColumn<T> = {
  id: string;
  title: string;
  width?: number;
  grow?: number;
  hideBelow?: number;
  cell: (item: T) => Element | Scalar;
  sortBy?: ((item: T) => Scalar) | "manual";
  defaultDescending?: boolean;
};
export type TablePagination = {
  offset: number;
  pageSize: number;
  onChange: (offset: number) => unknown;
  status?: Child;
};
export type DataTableProps<T> = {
  id: string;
  width: number;
  rows: readonly T[];
  columns: readonly DataColumn<T>[];
  rowKey: (item: T) => Key;
  rowHeight?: number;
  rowSize?: number;
  headerHeight?: number;
  headerBackground?: number;
  background?: number;
  padding?: number;
  gap?: number;
  divided?: boolean;
  selected?: Key | ReadonlySet<Key>;
  onSelectionChange?: (keys: Set<Key>) => unknown;
  density?: ControlSize;
  striped?: boolean;
  onRowClick?: (item: T) => unknown;
  sort?: TableSort;
  onSort?: (sort: TableSort) => unknown;
  query?: string;
  searchText?: (item: T) => string;
  pagination?: TablePagination;
  empty?: Child;
  notice?: Child;
};

function compare(a: Scalar, b: Scalar, descending: boolean) {
  const missingA = a == null || (typeof a === "number" && !Number.isFinite(a));
  const missingB = b == null || (typeof b === "number" && !Number.isFinite(b));
  if (missingA || missingB) return Number(missingA) - Number(missingB);
  return (descending ? -1 : 1) * (a! < b! ? -1 : a! > b! ? 1 : 0);
}

// Fixed widths have priority. Share the remaining space between flexible
// columns, with the same measurements for the header and every visible row.
function layout<T>(columns: readonly DataColumn<T>[], width: number, pad: number, gap: number) {
  const visible = columns.filter((c) => c.hideBelow == null || c.hideBelow <= width);
  let fixed = 0,
    weight = 0;
  const ids = new Set<string>();
  for (const c of visible) {
    if (ids.has(c.id)) throw Error("Duplicate table column: " + c.id);
    ids.add(c.id);
    const n = c.width ?? c.grow ?? 1;
    if (!Number.isFinite(n) || n <= 0) throw Error("Invalid table column size");
    if (c.width != null) fixed += n;
    else weight += n;
  }
  const room = Math.max(0, width - 2 * pad - gap * Math.max(0, visible.length - 1));
  const scale = fixed > room ? room / fixed : 1;
  const unit = weight ? Math.max(0, room - fixed) / weight : 0;
  return visible.map((c) => ({ column: c, width: c.width == null ? (c.grow ?? 1) * unit : c.width * scale }));
}

// Size a custom cell directly. An extra wrapper per cell is expensive on
// large pages, and mutating an existing element would break incremental diff.
function sized(value: Element | Scalar, width: number) {
  if (value == null || typeof value !== "object") return <Text width={width}>{value ?? ""}</Text>;
  return { ...value, style: { ...value.style, width, flex: false } };
}

export function DataTable<T>({
  id,
  width,
  rows,
  columns,
  rowKey,
  density = "md",
  rowHeight = getTheme().row[density],
  rowSize = getTheme().font.body,
  headerHeight = getTheme().row[density],
  headerBackground = palette.panel,
  background = palette.canvas,
  padding = getTheme().spacing.md,
  gap = 0,
  divided = false,
  selected,
  onSelectionChange,
  striped = false,
  onRowClick,
  sort,
  onSort,
  query,
  searchText,
  pagination,
  empty,
  notice,
}: DataTableProps<T>) {
  const checkWidth = 24;
  const cells = layout(columns, width - (onSelectionChange ? checkWidth + gap : 0), padding, gap);
  const needle = query?.toLowerCase();
  let items =
    needle && searchText ? rows.filter((item) => searchText(item).toLowerCase().includes(needle)) : rows;
  const by = sort && columns.find((c) => c.id === sort.column)?.sortBy;
  if (sort && typeof by === "function") {
    items = items.slice().sort((a, b) => compare(by(a), by(b), sort.descending));
  }
  const total = items.length;
  let start = 0;
  if (pagination) {
    const { offset, pageSize } = pagination;
    if (!Number.isSafeInteger(pageSize) || pageSize < 1 || !Number.isSafeInteger(offset))
      throw Error("Invalid table page");
    start = Math.max(0, Math.floor(Math.min(offset, total - 1) / pageSize) * pageSize);
    items = items.slice(start, start + pageSize);
  }
  const end = start + items.length;
  const inset: [number, number] = [padding, 0];
  const ids = new Set<Key>();
  const selection = typeof selected === "object" ? selected : new Set(selected == null ? [] : [selected]);
  const pageKeys = onSelectionChange ? items.map(rowKey) : [];
  function check(keys: Key[], label: string) {
    const all = keys.length > 0 && keys.every(k => selection.has(k));
    const some = !all && keys.some(k => selection.has(k));
    return (
      <Row width={checkWidth} height={Math.max(1, Math.min(rowHeight, headerHeight) - 2)} center tooltip={label}
        color={all || some ? palette.accent : palette.muted}
        onClick={!keys.length ? undefined : () => {
          const next = new Set(selection);
          for (const key of keys) {
            if (all) next.delete(key);
            else next.add(key);
          }
          return onSelectionChange?.(next);
        }}>
        {all ? "☑" : some ? "⊟" : "☐"}
      </Row>
    );
  }
  return (
    <Column flex>
      {divided && <Divider />}
      <Row
        height={headerHeight}
        gap={gap}
        padding={inset}
        background={headerBackground}
        size={getTheme().font.caption}
        color={palette.muted}
      >
        {onSelectionChange && check(pageKeys, "Select page")}
        {cells.map(({ column: c, width }) => {
          const current = sort?.column === c.id;
          return c.sortBy && onSort ? (
            <Row
              key={c.id}
              width={width}
              color={current ? palette.accent : palette.muted}
              onClick={() =>
                onSort({ column: c.id, descending: current ? !sort.descending : !!c.defaultDescending })
              }
            >
              {c.title}
              {current && (sort.descending ? " ↓" : " ↑")}
            </Row>
          ) : (
            <Text key={c.id} width={width}>
              {c.title}
            </Text>
          );
        })}
      </Row>
      {divided && <Divider />}
      {items.length ? (
        <VirtualList id={id} rowHeight={rowHeight} background={divided ? palette.border : background}>
          {items.map((item, index) => {
            const key = pageKeys[index] ?? rowKey(item);
            if (ids.has(key)) throw Error("Duplicate table row: " + key);
            ids.add(key);
            const chosen = selection.has(key);
            return (
              <Row
                key={key}
                gap={gap}
                padding={inset}
                height={rowHeight - Number(divided)}
                size={rowSize}
                background={chosen ? palette.selected : striped && index % 2 ? palette.panel : background}
                hover={onRowClick ? palette.hover : undefined}
                onClick={onRowClick ? () => onRowClick(item) : undefined}
              >
                {onSelectionChange && check([key], "Select row " + (start + index + 1))}
                {cells.map(({ column, width }) => sized(column.cell(item), width))}
              </Row>
            );
          })}
        </VirtualList>
      ) : (
        <Column flex center gap={10}>
          {empty ?? "No rows"}
        </Column>
      )}
      {notice}
      {pagination && [
        <Divider />,
        <Row height={45} gap={9} padding={inset}>
          <Text size={getTheme().font.caption} color={palette.muted} flex>
            {(total ? start + 1 : 0) + "–" + end + " of " + total}
          </Text>
          {start > 0 && (
            <Button onClick={() => pagination.onChange(start - pagination.pageSize)}>Previous</Button>
          )}
          {end < total && <Button onClick={() => pagination.onChange(end)}>Next</Button>}
          {pagination.status}
        </Row>,
      ]}
    </Column>
  );
}
