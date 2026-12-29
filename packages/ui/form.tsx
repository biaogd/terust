/** @jsxImportSource @terust/ui */
import { createSignal, createMemo } from "solid-js";
import { Button } from "./components";
import { Column, Row, Text, type InputProps } from "./primitives";
import type { Props } from "./jsx-runtime";
import { getTheme } from "./theme";

type Values = Record<string, string | number | boolean>;
export type FormErrors<T> = Partial<Record<keyof T, string>>;
export type FormOptions<T extends Values> = {
  initial: T;
  validate?: (values: Readonly<T>) => FormErrors<T>;
  onSubmit: (values: Readonly<T>) => unknown;
};
type StringKey<T> = { [K in keyof T]: T[K] extends string ? K : never }[keyof T] & string;

export function createForm<T extends Values>({ initial, validate, onSubmit }: FormOptions<T>) {
  const [defaults, setDefaults] = createSignal({ ...initial });
  const [values, setValues] = createSignal({ ...initial });
  const [errors, setErrors] = createSignal<FormErrors<T>>({});
  const [failure, setFailure] = createSignal("");
  const [submitting, setSubmitting] = createSignal(false);
  const dirty = createMemo(() => Object.keys(defaults()).some((k) => values()[k] !== defaults()[k]));
  let attempted = false,
    version = 0;
  function set<K extends keyof T>(name: K, value: T[K]) {
    const next = { ...values(), [name]: value };
    setValues(() => next);
    setFailure("");
    if (attempted && validate) setErrors(() => validate(next));
  }
  function reset(next?: T) {
    version++;
    if (next) setDefaults(() => ({ ...next }));
    setValues(() => ({ ...defaults() }));
    attempted = false;
    setSubmitting(false);
    setFailure("");
    setErrors({});
  }
  async function submit() {
    if (submitting()) return false;
    attempted = true;
    const snapshot = values(),
      issues = validate?.(snapshot) ?? {};
    setFailure("");
    setErrors(issues);
    if (Object.values(issues).some(Boolean)) return false;
    const request = ++version;
    setSubmitting(true);
    try {
      await onSubmit(snapshot);
      return request === version;
    } catch (e) {
      if (request === version && snapshot === values())
        setFailure((e instanceof Error ? e.message : String(e)).slice(0, 512));
      return false;
    } finally {
      if (request === version) setSubmitting(false);
    }
  }
  function input<K extends StringKey<T>>(name: K, id: string = name): InputProps {
    return {
      id,
      value: String(values()[name]),
      onChange: (v) => set(name, v as T[K]),
      onSubmit: (v) => {
        if (!submitting()) {
          set(name, v as T[K]);
          return submit();
        }
      },
    };
  }
  return {
    values: () => values() as Readonly<T>,
    errors: () => errors() as Readonly<FormErrors<T>>,
    failure: () => failure(),
    submitting: () => submitting(),
    dirty,
    set,
    reset,
    submit,
    input,
  };
}

type Controller = {
  failure: () => string;
  submitting: () => boolean;
  submit: () => Promise<boolean>;
  reset: () => void;
};
export function Form({
  form,
  children,
  submitLabel = "Submit",
  resetLabel,
  actions,
  ...p
}: Props & {
  form: Controller;
  submitLabel?: string;
  resetLabel?: string;
  actions?: Props["children"];
}) {
  const t = getTheme(),
    busy = form.submitting();
  return (
    <Column gap={t.spacing.md} {...p}>
      {children}
      {form.failure() && (
        <Text wrap color={t.danger} size={t.font.body}>
          {form.failure()}
        </Text>
      )}
      <Row gap={t.spacing.sm}>
        <Button variant="primary" disabled={busy} onClick={() => form.submit()}>
          {busy ? "Submitting…" : submitLabel}
        </Button>
        {resetLabel && (
          <Button disabled={busy} onClick={() => form.reset()}>
            {resetLabel}
          </Button>
        )}
        {actions}
      </Row>
    </Column>
  );
}
