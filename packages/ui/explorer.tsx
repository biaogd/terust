/** @jsxImportSource @terust/ui */
import { Column, Row, Text, VirtualList } from "./primitives";
import { Button, Card, Divider, PropertyList, type Property } from "./components";
import { getTheme, type ControlSize } from "./theme";
import type { Key, Child } from "./jsx-runtime";

export type TreeNode = {
  id: Key;
  label: string;
  children?: readonly TreeNode[];
  trailing?: Child;
  disabled?: boolean;
};

function toggle(keys: ReadonlySet<Key>, id: Key) {
  const next = new Set(keys);
  if (!next.delete(id)) next.add(id);
  return next;
}

export function TreeView({
  id, nodes, expanded, onExpand, selected, onSelect, scale = "md", query = "", empty = "No matches",
}: {
  id: string; nodes: readonly TreeNode[]; expanded: ReadonlySet<Key>;
  onExpand: (next: Set<Key>) => unknown; selected?: Key; onSelect?: (node: TreeNode) => unknown;
  scale?: ControlSize; query?: string; empty?: Child;
}) {
  const t = getTheme(), needle = query.trim().toLowerCase(), seen = new Set<Key>();
  const rows: { node: TreeNode; depth: number; open: boolean }[] = [];
  // Filtering reveals matching branches without modifying the saved expansion set.
  function visit(node: TreeNode, depth: number, includeAll: boolean) {
    if (seen.has(node.id) || depth > 64) throw Error("Duplicate tree key or excessive depth");
    seen.add(node.id);
    const matches = includeAll || node.label.toLowerCase().includes(needle);
    const open = !!node.children?.length && (needle !== "" || expanded.has(node.id));
    const index = rows.length;
    rows.push({ node, depth, open });
    if (open) for (const child of node.children!) visit(child, depth + 1, matches);
    if (!matches && rows.length === index + 1) rows.pop();
  }
  for (const node of nodes) visit(node, 0, !needle);
  if (!rows.length) return <Column center flex color={t.muted}>{empty}</Column>;
  const height = t.row[scale];
  return (
    <VirtualList id={id} rowHeight={height}>
      {rows.map(({ node, depth, open }) => {
        const branch = !!node.children?.length;
        const expand = branch && !node.disabled && !needle ? () => onExpand(toggle(expanded, node.id)) : undefined;
        const active = selected === node.id;
        return (
          <Row key={node.id} height={height} padding={[t.spacing.sm, 0]} gap={t.spacing.xs}
            radius={t.radius.md} hover={node.disabled ? undefined : t.hover}
            color={node.disabled ? t.muted : active ? t.accent : t.foreground}
            background={active ? t.selected : undefined}
            size={scale === "sm" ? t.font.caption : t.font.body}
            onClick={node.disabled ? undefined : expand ?? (onSelect ? () => onSelect(node) : undefined)}>
            <Column width={Math.min(8, depth) * t.spacing.md} />
            <Row center width={16} color={t.muted}>{branch ? open ? "▾" : "▸" : "·"}</Row>
            <Text flex bold={branch}>{node.label}</Text>
            {node.trailing}
          </Row>
        );
      })}
    </VirtualList>
  );
}

export type PropertySection = { id: Key; title: string; items: readonly Property[] };
export function PropertyPanel({
  sections, collapsed = new Set<Key>(), onCollapse, labelWidth, empty, title,
}: {
  sections: readonly PropertySection[]; title?: string; labelWidth?: number; empty?: string;
  collapsed?: ReadonlySet<Key>; onCollapse?: (next: Set<Key>) => unknown;
}) {
  const t = getTheme();
  return (
    <Card padding={t.spacing.md} gap={t.spacing.sm}>
      {title && <Text bold size={t.font.heading}>{title}</Text>}
      {sections.map(({ id, title, items }, i) => (
        <Column key={id} gap={t.spacing.sm}>
          {i > 0 && <Divider />}
          {onCollapse ? (
            <Button variant="ghost" scale="sm" padding={0} center={false}
              onClick={() => onCollapse(toggle(collapsed, id))}>
              {collapsed.has(id) ? "▸" : "▾"}<Text bold>{title}</Text>
            </Button>
          ) : <Text bold>{title}</Text>}
          {!collapsed.has(id) && <PropertyList items={items} labelWidth={labelWidth} empty={empty} />}
        </Column>
      ))}
    </Card>
  );
}
