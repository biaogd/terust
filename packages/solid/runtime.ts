import { batch, createSignal, type JSX } from "solid-js";
import { decode, encode } from "../protocol/postcard";
import type { Size } from "../protocol";
import { deliver, takeRequests, checkFailure, report, theme as readTheme } from "../host";
import { getTheme, setThemeMode, syncSystemTheme, systemThemeChanged, type Theme } from "../ui/theme";
import { mount } from "./universal";
export * as host from "../host/public";

export type Context = {
  target: string;
  size: () => Size;
  connected: () => boolean;
  dark: () => boolean;
  theme: () => Theme;
  syncTheme: () => Promise<void>;
  setDark: (v: boolean) => void;
};

// One realm per window. Host callbacks run after Open, on Escape, or
// when the SSH session ends, independently of component disposal.
type Hook = () => unknown;
const mounted: Hook[] = [],
  escape: Hook[] = [],
  cleanup: Hook[] = [];
export function onMount(fn: Hook) {
  mounted.push(fn);
}
export function onEscape(fn: Hook) {
  escape.push(fn);
}
export function onDisconnect(fn: Hook) {
  cleanup.push(fn);
}
function invoke(fn: Hook) {
  const value = fn();
  if (value instanceof Promise) value.catch(report);
}

export function render(
  view: (ctx: Context) => JSX.Element | (() => JSX.Element),
  options: { syncTheme?: boolean; beforeFlush?: (ctx: Context) => void } = {},
) {
  const [size, resize] = createSignal<Size>({ width: 0, height: 0 });
  const [connected, setConnected] = createSignal(true);
  const dark = () => getTheme().dark;
  let ui: ReturnType<typeof mount> | undefined;
  Object.assign(globalThis, {
    terustDispatch(input: ArrayBuffer) {
      const e = decode(input);
      batch(() => {
        deliver(e);
        if (e === "Disconnected") {
          setConnected(false);
          cleanup.splice(0).reverse().forEach(invoke);
        } else if (e === "Escape") escape.forEach(invoke);
        else if ("Open" in e) {
          const ctx: Context = {
            target: e.Open,
            size,
            connected,
            dark,
            theme: getTheme,
            syncTheme: () => syncSystemTheme(readTheme),
            setDark: (v) => setThemeMode(v ? "dark" : "light"),
          };
          if (options.syncTheme) onMount(ctx.syncTheme);
          ui = mount(
            () => view(ctx),
            () => options.beforeFlush?.(ctx),
          );
          mounted.splice(0).forEach(invoke);
        } else if ("ThemeChanged" in e) systemThemeChanged(e.ThemeChanged.dark);
        else if ("Resize" in e) resize(e.Resize);
        else if ("Input" in e) invoke(() => ui?.dispatch(...e.Input));
      });
    },
    terustFlush() {
      if (connected()) checkFailure();
      if (!ui) throw Error("Missing Open");
      return encode({ patches: ui.flush(), requests: takeRequests(), light: !dark() });
    },
  });
}
