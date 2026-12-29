import { createSignal } from "solid-js";
import { render, Button, Card, Column, Text } from "@terust/solid";

function Counter() {
  const [count, setCount] = createSignal(0);
  return (
    <Column gap={8}>
      <Text>Clicks {count()}</Text>
      <Button variant="primary" onClick={() => setCount((n) => n + 1)}>
        Count
      </Button>
    </Column>
  );
}

render(
  (ctx) => (
    <Column padding={20}>
      <Card>
        <Text bold>{ctx.target}</Text>
        <Counter />
      </Card>
    </Column>
  ),
  { syncTheme: true },
);
