/** @jsxImportSource @terust/ui */
import { Button } from "./components";
import { getTheme, palette } from "./theme";
import { Column, Icon, Row, ScrollRow, Terminal, Text } from "./primitives";

export type TerminalTab = { id: number; title: string; command: string };
export type TerminalTabsProps = {
  id: string;
  tabs: readonly TerminalTab[];
  active: number;
  collapsed?: boolean;
  onSelect: (id: number) => unknown;
  onClose: (id: number, error?: string) => unknown;
  onCollapse?: (collapsed: boolean) => unknown;
};

// Mount every live session once. The bar and terminal siblings all have keys
// so removing a background tab cannot reassign another terminal's handler.
export function TerminalTabs({
  id,
  tabs,
  active,
  collapsed = false,
  onSelect,
  onClose,
  onCollapse,
}: TerminalTabsProps) {
  const ids = new Set<number>();
  for (const tab of tabs) {
    if (!Number.isSafeInteger(tab.id) || tab.id < 0 || ids.has(tab.id))
      throw Error("Expected unique non-negative terminal IDs");
    ids.add(tab.id);
  }
  return (
    <Column flex={!collapsed} height={collapsed ? 37 : undefined}>
      <Row key="bar" height={37} background={palette.panel}>
        <ScrollRow id={id} height={36}>
          {tabs.map((t) => (
            <Row
              key={t.id}
              height={36}
              gap={getTheme().spacing.md}
              padding={[12, 0]}
              hover={palette.hover}
              background={t.id === active ? palette.selected : palette.panel}
              color={t.id === active ? palette.accent : palette.muted}
            >
              <Row gap={getTheme().spacing.sm} height={36} onClick={() => onSelect(t.id)}>
                <Icon name="shell" />
                <Text size={getTheme().font.body}>{t.title}</Text>
              </Row>
              <Icon name="x" side={13} tooltip="Close terminal" onClick={() => onClose(t.id)} />
            </Row>
          ))}
        </ScrollRow>
        {onCollapse && (
          <Button
            icon={collapsed ? "up" : "down"}
            background={palette.panel}
            tooltip={collapsed ? "Expand terminals" : "Collapse terminals"}
            onClick={() => onCollapse(!collapsed)}
          />
        )}
      </Row>
      {tabs.map((t) => (
        <Terminal
          key={t.id}
          id={t.id}
          title={t.title}
          command={t.command}
          visible={!collapsed && active === t.id}
          onClose={(error) => onClose(t.id, error)}
        />
      ))}
    </Column>
  );
}
