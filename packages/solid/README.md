# @terust/solid

Write a Terust plugin with Solid signals, TSX and native GPUI controls. The CLI compiles TSX with Solid's universal transform. The resulting plugin runs in the shared QuickJS Wasm engine on Terust ABI 9.

## Start a project

Use Node.js 20.19+ and the matching CLI and Solid SDK tarballs in one folder.

```sh
npm exec --yes --package=./terust-cli-0.3.0.tgz -- terust init counter --local .
cd counter
npm install
npm run build
```

When both packages are available in your registry, use `npx @terust/cli@0.3.0 init counter`. The template pins the dependencies, sets `jsx` to `preserve` and sets `jsxImportSource` to `@terust/solid`. Keep those options in the project tsconfig.json. Run `npm run dev` to rebuild on changes. Install the entire dist folder from Settings → Plugins. Increment the manifest version before upgrading an installed copy.

## A native view

```tsx
import { createSignal, Show } from "solid-js";
import { render, Button, Column, Text } from "@terust/solid";

render(ctx => {
  const [count, setCount] = createSignal(0);
  return (
    <Column padding={20} gap={8}>
      <Text bold>{ctx.target}</Text>
      <Button onClick={() => setCount(n => n + 1)}>Count</Button>
      <Show when={count() > 0}><Text>Clicks {count()}</Text></Show>
    </Column>
  );
}, { syncTheme: true });
```

- Return a single root. Use Solid's `For`, `Show`, `createMemo` and signals for reactive content. Read props inside tracked expressions. HTML, CSS, browser APIs and Node.js built-ins are unavailable in the plugin.
- Import controls, `createForm` and `createJsonViewer` from `@terust/solid`. Native components share the SDK's theme, layout, chart rendering, input and terminal behavior. Use `ctx.size()`, `ctx.connected()` and `ctx.theme()` in expressions. Declare the theme permission for `syncTheme`.
- Import `host`, `onEscape` and `onDisconnect` from this package. Declare required permissions in plugin.toml. Solid disposal and an SSH disconnect have different lifetimes.
- The renderer writes changed layout and text nodes directly to Postcard patches. Composite controls reconcile their own native subtrees. For dense lists, `nativeElement(<Row ... />)` captures one native element and `<Native view={...} />` displays cached elements. The optional `beforeFlush(ctx)` hook can publish external model changes into signals before sending a frame.

See the [Monitor example](https://github.com/biaogd/terust/tree/main/plugins/monitor) and [plugin guide](https://github.com/biaogd/terust/blob/main/docs/plugin-tsx.md).
