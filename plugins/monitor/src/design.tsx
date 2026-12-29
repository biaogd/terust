import { createSignal, createMemo } from "solid-js";
import {
  configureTheme,
  DARK,
  LIGHT,
  getTheme,
  setThemeMode,
  setPalette,
  type ThemeMode,
} from "@terust/solid";

const palettes = {
  dark: {
    ...DARK,
    canvas: 0x090b10,
    panel: 0x12151d,
    border: 0x2d3340,
    control: 0x212631,
    selected: 0x26321b,
    hover: 0x252b37,
    accent: 0xc0f968,
    info: 0x51d9eb,
    purple: 0xab94ff,
    foreground: 0xf6f7fb,
    muted: 0x9ba5b9,
    secondary: 0xc2cada,
    warning: 0xffbb66,
    danger: 0xff7c99,
  },
  light: {
    ...LIGHT,
    canvas: 0xf2f4f9,
    panel: 0xffffff,
    accent: 0x427208,
    info: 0x007787,
    purple: 0x6944da,
    selected: 0xe6f5cc,
    control: 0xe4e8f1,
    muted: 0x58647c,
    foreground: 0x151926,
  },
};

// GPUI editors use the host's text color. Keep the SDK subscribed to the host
// appearance while previewing a palette override in this plugin window.
export const [appearance, setAppearance] = createSignal<ThemeMode>("system");
export function preview(mode: ThemeMode) {
  setAppearance(mode);
  if (mode === "system") setThemeMode("system");
  else setPalette(palettes[mode]);
}
export function editorBackground() {
  const t = getTheme();
  return appearance() === "system" || t.dark === (appearance() === "dark")
    ? t.canvas
    : t.dark
      ? 0x273142
      : 0xdbe1ee;
}

export function setupTheme() {
  configureTheme({
    ...palettes,
    spacing: { lg: 14, xl: 18 },
    font: { axis: 11 },
    radius: { lg: 15, md: 9, sm: 7 },
  });
}

function mix(a: number, b: number, amount: number) {
  const channel = (shift: number) =>
    Math.round(((a >> shift) & 255) * (1 - amount) + ((b >> shift) & 255) * amount);
  return (channel(16) << 16) | (channel(8) << 8) | channel(0);
}

export const colors = createMemo(() => {
  const t = getTheme();
  return [t.accent, t.info, t.purple, t.warning];
});
export const tints = createMemo(() => colors().map((c) => mix(getTheme().panel, c, 0.1)));
