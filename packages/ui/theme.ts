import { createSignal, createMemo } from "solid-js";
export const DARK = {
  canvas: 0x101b27,
  panel: 0x151f2d,
  control: 0x233347,
  border: 0x293948,
  hover: 0x293e52,
  selected: 0x183b3b,
  accent: 0x57dec0,
  foreground: 0xe5edf6,
  muted: 0x99adc2,
  danger: 0xff9093,
  info: 0x76bcff,
  warning: 0xf4ba72,
  purple: 0xb49aff,
  secondary: 0xbac9da,
  overlay: 0x060d16b9,
};
export const LIGHT = {
  canvas: 0xf1f4f8,
  panel: 0xffffff,
  control: 0xe5ebf3,
  border: 0xd0dae5,
  hover: 0xdbe5ef,
  selected: 0xd5f2ec,
  accent: 0x007a67,
  foreground: 0x1b2c40,
  muted: 0x536980,
  danger: 0xb42744,
  info: 0x1462aa,
  warning: 0x985305,
  purple: 0x7448ae,
  secondary: 0x40546b,
  overlay: 0x17253655,
};

export type Palette = typeof DARK;
export type ThemeMode = "system" | "dark" | "light";
export type ControlSize = "sm" | "md" | "lg";
const defaults = {
  spacing: { xs: 4, sm: 8, md: 12, lg: 16, xl: 20 },
  radius: { sm: 5, md: 7, lg: 12 },
  font: { axis: 10, caption: 12, body: 13, heading: 16, title: 20, metric: 22 },
  controlHeight: { sm: 28, md: 33, lg: 40 },
  row: { sm: 28, md: 36, lg: 44 },
  breakpoint: { compact: 640, wide: 1000 },
};
export type Theme = Palette & typeof defaults & { dark: boolean };
export type ThemeOptions = {
  dark?: Partial<Palette>;
  light?: Partial<Palette>;
  spacing?: Partial<typeof defaults.spacing>;
  radius?: Partial<typeof defaults.radius>;
  font?: Partial<typeof defaults.font>;
  controlHeight?: Partial<typeof defaults.controlHeight>;
  row?: Partial<typeof defaults.row>;
  breakpoint?: Partial<typeof defaults.breakpoint>;
};

// Each QuickJS window has a separate module instance. Components and memoized
// subtrees read the same signal, including when a system change arrives later.
const [mode, setMode] = createSignal<ThemeMode>("system");
const [systemDark, setSystemDark] = createSignal(true);
const [config, setConfig] = createSignal<ThemeOptions>({});
const [custom, setCustom] = createSignal<Partial<Palette> | undefined>(undefined);
export const themeMode = () => mode();
export function setThemeMode(next: ThemeMode) {
  setMode(next);
  setCustom(undefined);
}
export function configureTheme(options: ThemeOptions) {
  const points = { ...defaults.breakpoint, ...options.breakpoint };
  if (!(points.compact > 0 && points.compact <= points.wide && Number.isFinite(points.wide)))
    throw Error("Invalid theme breakpoints");
  for (const [group, min, max] of [
    [options.font, 6, 96], [options.spacing, 0, 16384], [options.radius, 0, 16384],
    [options.controlHeight, 1, 4096], [options.row, 2, 4096],
  ] as const) {
    if (group && Object.values(group).some(n => !(n >= min && n <= max)))
      throw Error("Invalid theme size");
  }
  setConfig(options);
}
export const getTheme = createMemo<Theme>(() => {
  const dark = mode() === "system" ? systemDark() : mode() === "dark";
  const base = dark ? DARK : LIGHT,
    options = config();
  return {
    ...base,
    ...(dark ? options.dark : options.light),
    ...custom(),
    dark,
    spacing: { ...defaults.spacing, ...options.spacing },
    radius: { ...defaults.radius, ...options.radius },
    font: { ...defaults.font, ...options.font },
    controlHeight: { ...defaults.controlHeight, ...options.controlHeight },
    row: { ...defaults.row, ...options.row },
    breakpoint: { ...defaults.breakpoint, ...options.breakpoint },
  };
});

export function controlStyle(scale: ControlSize = "md", state: "default" | "selected" | "disabled" = "default") {
  const t = getTheme();
  return {
    height: t.controlHeight[scale],
    radius: scale === "sm" ? t.radius.sm : t.radius.md,
    gap: t.spacing.sm,
    padding: [scale === "sm" ? t.spacing.sm : t.spacing.md, 0] as [number, number],
    size: scale === "sm" ? t.font.caption : t.font.body,
    color: state === "disabled" ? t.muted : state === "selected" ? t.accent : t.foreground,
    background: state === "selected" ? t.selected : t.control,
    hover: state === "disabled" ? undefined : t.hover,
  };
}

// Preserve the original flat palette API for plugins compiled against ABI 8.
export function setPalette(next: Partial<Palette>) {
  if (next === DARK || next === LIGHT) setThemeMode(next === DARK ? "dark" : "light");
  else setCustom(next);
}
export const palette = Object.defineProperties(
  {} as Palette,
  Object.fromEntries(
    (Object.keys(DARK) as (keyof Palette)[]).map((key) => [
      key,
      { enumerable: true, get: () => getTheme()[key] },
    ]),
  ),
);

let revision = 0;
export function systemThemeChanged(dark: boolean) {
  revision++;
  setSystemDark(dark);
}
export async function syncSystemTheme(load: () => Promise<{ dark: boolean }>) {
  const request = ++revision;
  const { dark } = await load();
  if (revision === request) setSystemDark(dark);
}
