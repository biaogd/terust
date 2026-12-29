/** @jsxImportSource @terust/solid */
import { Row, Text } from "@terust/solid";
import { theme } from "./state";
export function Tab(p: { active?: boolean; label: string; onClick: () => void }) {
  return (
    <Row
      center
      height={26}
      padding={[10, 0]}
      radius={6}
      size={12}
      background={p.active ? theme().control : undefined}
      color={p.active ? theme().foreground : theme().muted}
      hover={p.active ? theme().control : theme().hover}
      bold={p.active}
      onClick={() => p.onClick()}
    >
      <Text>{p.label}</Text>
    </Row>
  );
}
