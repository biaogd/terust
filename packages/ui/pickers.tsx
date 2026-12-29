/** @jsxImportSource @terust/ui */
import { Button, Card, Divider } from "./components";
import { Column, Popup, Row, ScrollView, Spacer, Text } from "./primitives";
import { node, type Child, type Props } from "./jsx-runtime";
import { controlStyle, getTheme, type ControlSize } from "./theme";

type Trigger = { id: string; disabled?: boolean; width?: number; scale?: ControlSize };
type Option = { value: string; label: string; disabled?: boolean };
type Entry = Option & { hint?: string; danger?: boolean };

function Picker({ id, width, scale, label, disabled, children }: Trigger & { label: string; children: Child }) {
  const trigger = <Button width={width} scale={scale} disabled={disabled}>
    <Text flex={width != null}>{label}</Text>
    <Text color={getTheme().muted}>▾</Text>
  </Button>;
  return disabled ? trigger : <Popup id={id}>{trigger}{children}</Popup>;
}

function MenuAction({ stay, ...p }: Props & { stay?: boolean }) {
  return node(stay && p.onClick ? "MenuRow" : "Row", p);
}

function Options({ items, id, width = 208, selected, multiple, onPick }: {
  id: string; width?: number; items: readonly Entry[]; selected: Set<string>;
  multiple: boolean; onPick: (key: string) => unknown;
}) {
  const t = getTheme();
  if (new Set(items.map(o => o.value)).size !== items.length) throw Error("Duplicate menu value");
  const entries = items.map(({ value, label, hint, disabled, danger }) => {
    const checked = selected.has(value);
    const state = disabled ? "disabled" : checked ? "selected" : "default";
    const style = controlStyle("md", state);
    return (
      <MenuAction key={value} {...style} stay={multiple}
        background={checked ? t.selected : t.panel}
        color={danger && !disabled ? t.danger : style.color}
        onClick={disabled ? undefined : () => onPick(value)}>
        <Text flex>{label}</Text>
        {hint && <Text color={t.muted} size={t.font.caption}>{hint}</Text>}
        {(multiple || checked) && <Text color={checked ? t.accent : t.muted}>{checked ? "✓" : "○"}</Text>}
      </MenuAction>
    );
  });
  return (
    <Card width={width} padding={t.spacing.xs} gap={0}>
      {!entries.length ? <Text color={t.muted}>No options</Text> : entries.length <= 7 ? entries :
        <ScrollView id={id} flex={false} height={7 * t.controlHeight.md}>{entries}</ScrollView>}
    </Card>
  );
}

export function DropdownMenu({ items, value, label, onSelect, menuWidth, ...p }: Trigger & {
  label: string; items: readonly Entry[]; value?: string; menuWidth?: number;
  onSelect: (value: string) => unknown;
}) {
  return (
    <Picker {...p} label={label}>
      <Options id={p.id} items={items} selected={new Set(value == null ? [] : [value])}
        width={menuWidth} multiple={false} onPick={onSelect} />
    </Picker>
  );
}

export function MultiSelect({ items, value, onChange, placeholder = "Choose…", menuWidth, ...p }: Trigger & {
  items: readonly Option[]; value: readonly string[]; placeholder?: string; menuWidth?: number;
  onChange: (values: string[]) => unknown;
}) {
  const selected = new Set(value);
  const names = items.filter(item => selected.has(item.value)).map(item => item.label);
  const label = names.length > 1 ? names.length + " selected" : names[0] ?? placeholder;
  return (
    <Picker {...p} label={label}>
      <Options id={p.id} width={menuWidth} multiple items={items} selected={selected}
        onPick={(key) => {
          const next = new Set(selected);
          if (!next.delete(key)) next.add(key);
          return onChange([...next]);
        }} />
    </Picker>
  );
}

// Calendar arithmetic is independent of timezone, locale and the guest clock.
const two = (v: number) => String(v).padStart(2, "0");
function monthInfo(month: string) {
  if (!/^[0-9]{4}-(0[1-9]|1[0-2])$/.test(month) || month.startsWith("0000"))
    throw Error("Expected YYYY-MM");
  const year = +month.slice(0, 4), m = +month.slice(5);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  const y = year - 1;
  const first = (y * 365 + Math.floor(y / 4) - Math.floor(y / 100) + Math.floor(y / 400)
    + days.slice(0, m - 1).reduce((a, b) => a + b, 0)) % 7;
  const adjacent = (step: number) => {
    const index = m - 1 + step;
    const target = year + Math.floor(index / 12);
    return target < 1 || target > 9999 ? undefined :
      String(target).padStart(4, "0") + "-" + two((index + 12) % 12 + 1);
  };
  return { first, days: days[m - 1], previous: adjacent(-1), next: adjacent(1) };
}

function validDate(date: string) {
  return /^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(date) &&
    +date.slice(8) >= 1 && +date.slice(8) <= monthInfo(date.slice(0, 7)).days;
}

export function DatePicker({
  month, value, min, max, onMonthChange, onChange, placeholder = "Choose date", ...p
}: Trigger & {
  month: string; value?: string; min?: string; max?: string; placeholder?: string;
  onMonthChange: (month: string) => unknown; onChange: (date: string) => unknown;
}) {
  const { first, days, previous, next } = monthInfo(month);
  if ([min, max, value].some(v => v != null && !validDate(v)) || (min && max && min > max))
    throw Error("Invalid date or range");
  const t = getTheme();
  const side = Math.max(32, t.controlHeight.sm);
  const nav = (target: string | undefined, symbol: string, name: string) => {
    const enabled = target && !(min && target < min.slice(0, 7) && target < month)
      && !(max && target > max.slice(0, 7) && target > month);
    return <MenuAction stay center width={side} tooltip={name}
      {...controlStyle("sm", enabled ? "default" : "disabled")}
      onClick={target && enabled ? () => onMonthChange(target) : undefined}>{symbol}</MenuAction>;
  };
  const weeks = Array.from({ length: Math.ceil((days + first) / 7) }, (_, week) => (
    <Row key={week}>
      {Array.from({ length: 7 }, (_, i) => {
        const day = week * 7 + i - first + 1;
        if (day < 1 || day > days) return <Column width={side} />;
        const date = month + "-" + two(day);
        const disabled = !!((min && date < min) || (max && date > max));
        return <Button key={date} variant="ghost" scale="sm" width={side} padding={0}
          disabled={disabled} selected={value === date} tooltip={date}
          onClick={() => onChange(date)}>{day}</Button>;
      })}
    </Row>
  ));
  return (
    <Picker {...p} label={value ?? placeholder}>
      <Card width={side * 7 + t.spacing.sm * 2 + 2} padding={t.spacing.sm} gap={t.spacing.xs}>
        <Row>
          {nav(previous, "‹", "Previous month")}
          <Spacer /><Text bold>{month}</Text><Spacer />
          {nav(next, "›", "Next month")}
        </Row>
        <Divider />
        <Row>
          {["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].map(d =>
            <Row center width={side} size={t.font.caption} color={t.muted}>{d}</Row>)}
        </Row>
        {weeks}
      </Card>
    </Picker>
  );
}
