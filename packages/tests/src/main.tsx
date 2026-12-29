/** @jsxImportSource @terust/solid */
import { createSignal, For } from "solid-js";
import { render, host, onMount, onEscape, onDisconnect, Column, Text, Button } from "@terust/solid";

render((ctx) => {
  const [names, setNames] = createSignal(["a", "b", "c"]),
    [result, setResult] = createSignal(ctx.target),
    [stream, setStream] = createSignal("");
  let timer: host.Task<void> | undefined;
  onMount(async () => {
    const task = host.ssh.stream("uptime", ({ data, stderr }) => {
      if (stderr) setStream(host.decodeText(data));
    });
    const exit = await task;
    setResult(String(exit.code));
    timer = host.sleep(500);
    try {
      await timer;
    } catch (err) {
      setResult(String(err));
    }
  });
  onEscape(() => timer?.cancel());
  onDisconnect(() => setResult("closed"));
  return (
    <Column>
      <Text>{result()}</Text>
      <Text>{stream()}</Text>
      <Button onClick={() => setNames((v) => v.slice().reverse())}>reverse</Button>
      <Column>
        <For each={names()}>
          {(s) => (
            <Button key={s} onClick={() => setNames((v) => v.filter((x) => x !== s))}>
              {s}
            </Button>
          )}
        </For>
      </Column>
      <Button
        onClick={async () => {
          try {
            await host.storage.get("test");
          } catch (e) {
            setResult(String(e));
          }
        }}
      >
        storage
      </Button>
    </Column>
  );
});
