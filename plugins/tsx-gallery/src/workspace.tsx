/** @jsxImportSource @terust/solid */
import { createSignal, createMemo } from "solid-js";
import {
  Badge,
  Button,
  Card,
  Column,
  Divider,
  Icon,
  Row,
  Spacer,
  Sparkline,
  Stack,
  StretchRow,
  Tabs,
  Text,
  Tooltip,
  getTheme,
  configureTheme,
  DARK,
  LIGHT,
  setThemeMode,
  setPalette,
  type ThemeMode,
  nativeElement,
  Native,
  type Child,
  type Props,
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
export const [appearance, setAppearance] = createSignal<ThemeMode>("dark");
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
    radius: { lg: 15, md: 9, sm: 7 },
  });
  preview("dark");
}

export const formatCount = (value: number) => String(value).replace(/\B(?=(\d{3})+(?!\d))/g, ",");

export function mix(a: number, b: number, amount: number) {
  const channel = (shift: number) =>
    Math.round(((a >> shift) & 255) * (1 - amount) + ((b >> shift) & 255) * amount);
  return (channel(16) << 16) | (channel(8) << 8) | channel(0);
}

// Cache the decorative layer across chart selections and search keystrokes.
const ribbon = createMemo(() => {
  const t = getTheme();
  return nativeElement(
    <Stack>
      {Array.from({ length: 30 }, (_, i) => {
        const z = i / 29;
        const color = z < 0.5 ? mix(t.purple, t.info, z * 2) : mix(t.info, t.accent, 2 * z - 1);
        const values = Array.from({ length: 128 }, (_, k) => {
          const x = k / 127;
          const y =
            0.28 * Math.sin(10.4 * x + z * 3.1 - 1.8) +
            0.14 * Math.sin(18 * x - z * 3.7 + 0.5) +
            0.065 * Math.cos(x * 6 - z * 5);
          return 0.5 + y * Math.sin(Math.PI * x) ** 0.6 + (0.5 - z) * 0.12;
        });
        return (
          <Sparkline
            key={i}
            variant="Line"
            flex
            values={values.map((v) => Math.max(0, Math.min(1, v)))}
            color={color}
          />
        );
      })}
    </Stack>,
  );
});

export function Ribbon() {
  return <Native view={ribbon()} />;
}

const pages = [
  { name: "Overview", icon: "grid", title: "Service overview" },
  { name: "Insights", icon: "activity", title: "Traffic insights" },
  { name: "Data", icon: "history", title: "Job history" },
  { name: "Controls", icon: "settings", title: "Preferences" },
  { name: "Lists", icon: "net", title: "Service explorer" },
];

export function frame(width: number) {
  const wide = width >= getTheme().breakpoint.wide;
  const rail = wide ? 96 : width >= 760 ? 62 : 0;
  const inset = wide ? 24 : 14;
  return { rail, inset, wide, content: Math.max(0, width - rail - 2 * inset) };
}

export function Surface(p: Props) {
  const t = getTheme();
  return <Card border={t.control} padding={t.spacing.xl} gap={t.spacing.lg} {...p} />;
}

export function Tile({ icon, color, side = 30 }: { icon: string; color: number; side?: number }) {
  const t = getTheme();
  return (
    <Row width={side} height={side} radius={t.radius.md} background={mix(t.panel, color, 0.12)} center>
      <Icon name={icon} side={side * 0.55} color={color} />
    </Row>
  );
}

export function Label(p: Props) {
  const t = getTheme();
  return <Row color={t.muted} size={t.font.caption} gap={6} {...p} />;
}

type WorkspaceProps = {
  width: number;
  page: string;
  navigate: (page: string) => void;
  target: string;
  status: string;
  connected: boolean;
  inspect: () => void;
  open: () => void;
  toggle?: () => void;
  collapsed: boolean;
  children: Child;
};

export function Workspace(p: WorkspaceProps) {
  const t = getTheme(),
    { rail, inset, wide, content } = frame(p.width);
  const compact = content < 540;
  const current = pages.find((item) => item.name === p.page)!;
  const nav = ({ name, icon }: typeof current) => {
    const active = name === p.page;
    return (
      <Column
        key={name}
        height={wide ? 60 : 40}
        gap={5}
        center
        radius={13}
        background={active ? t.selected : t.panel}
        color={active ? t.accent : t.muted}
        hover={active ? t.selected : t.control}
        tooltip={wide ? undefined : name}
        onClick={() => p.navigate(name)}
      >
        <Icon name={icon} side={19} />
        {wide && (
          <Text size={11} bold={active}>
            {name}
          </Text>
        )}
      </Column>
    );
  };
  const terminalLabel = p.toggle ? (p.collapsed ? "Expand terminals" : "Collapse terminals") : "Terminal";
  const actions = (
    <Row gap={8}>
      <Tooltip label="Run uname -s">
        <Button scale="sm" icon="server" variant="ghost" disabled={!p.connected} onClick={p.inspect}>
          {!compact && "Inspect OS"}
        </Button>
      </Tooltip>
      <Button
        scale="sm"
        icon="cli"
        variant="primary"
        disabled={!p.connected}
        onClick={p.toggle ?? p.open}
        tooltip={terminalLabel}
      >
        {!compact && terminalLabel}
      </Button>
    </Row>
  );
  return (
    <StretchRow flex background={t.canvas} color={t.foreground}>
      {rail > 0 && (
        <Column width={rail} scroll="gallery-nav" padding={[wide ? 10 : 11, 18]} background={t.panel} gap={6}>
          <Row height={40} center gap={3} tooltip="TSX Gallery">
            {[14, 26, 34, 21, 12].map((h, i) => (
              <Column key={i} width={5} height={h} radius={3} background={mix(t.accent, t.info, i / 4)} />
            ))}
          </Row>
          <Column height={10} />
          {pages.slice(0, 3).map(nav)}
          {wide && (
            <Column padding={[12, 9]}>
              <Divider background={t.control} />
            </Column>
          )}
          {pages.slice(3).map(nav)}
          <Spacer />
          <Column center gap={6} tooltip={p.target}>
            <Icon name="server" side={17} color={t.muted} />
            {wide && (
              <Badge size={10} color={p.connected ? t.accent : t.danger}>
                {p.connected ? "SSH" : "Offline"}
              </Badge>
            )}
          </Column>
        </Column>
      )}
      <Column flex padding={[inset, wide ? 17 : 12]} gap={14}>
        <Row height={38} gap={12}>
          <Text bold size={compact ? 18 : 23}>
            {current.title}
          </Text>
          {!compact && p.page !== "Controls" && (
            <Label mono radius={6} background={t.control} padding={[8, 4]} size={10}>
              SAMPLE DATA
            </Label>
          )}
          <Spacer />
          {content > 880 && (
            <Label size={11} mono tooltip={p.target}>
              {p.target.slice(p.target.lastIndexOf("@") + 1).slice(0, 32)}
            </Label>
          )}
          {actions}
        </Row>
        {!rail && <Tabs items={pages.map((x) => x.name)} value={p.page} scale="sm" onChange={p.navigate} />}
        {!!p.status && (
          <Label color={!p.connected ? t.muted : p.status.startsWith("Error") ? t.danger : t.accent}>
            <Text flex wrap>
              {p.status}
            </Text>
          </Label>
        )}
        {p.children}
      </Column>
    </StretchRow>
  );
}
