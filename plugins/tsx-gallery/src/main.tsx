/** @jsxImportSource @terust/solid */
import { createSignal } from "solid-js";
import {
  render,
  host,
  onMount,
  onEscape,
  onDisconnect,
  Column,
  Row,
  Text,
  Button,
  Spacer,
  Form,
  createForm,
  Drawer,
  JsonViewer,
  createJsonViewer,
  ScrollView,
  Terminal,
  VerticalSplit,
  Switch,
  Divider,
  Confirm,
  Stack,
  Select,
  Checkbox,
  Radio,
  NumberInput,
  TextArea,
  Field,
  Search,
  Dashboard,
  Progress,
} from "@terust/solid";
import { createDataView, createInsights } from "./dashboard";
import { createOverview, services } from "./overview";
import { createExplorer } from "./explorer";
import {
  Label,
  Surface,
  Tile,
  Workspace,
  frame,
  setupTheme,
  Ribbon,
  appearance,
  preview,
  editorBackground,
} from "./workspace";

render((ctx) => {
  setupTheme();
  const insights = createInsights(),
    data = createDataView();
  const overview = createOverview(),
    explorer = createExplorer();
  const [tab, setTab] = createSignal("Overview"),
    [enabled, setEnabled] = createSignal(true),
    [priority, setPriority] = createSignal("Normal");
  const [shell, setShell] = createSignal(false),
    [collapsed, setCollapsed] = createSignal(false),
    [dialog, setDialog] = createSignal(false),
    [status, setStatus] = createSignal("");
  const [drawer, setDrawer] = createSignal(false),
    json = createJsonViewer(),
    form = createForm({
      initial: { seconds: "30", notes: "" },
      validate: (values) => ({
        seconds:
          /^[0-9]+$/.test(values.seconds) && +values.seconds >= 1 && +values.seconds <= 3600
            ? undefined
            : "Enter 1 to 3600 seconds",
        notes: values.notes.length > 2000 ? "Keep notes under 2001 characters" : undefined,
      }),
      onSubmit: () => setDialog(true),
    }),
    [region, setRegion] = createSignal("West");
  onMount(ctx.syncTheme);
  onMount(async () => {
    const value = await host.storage.get("notes");
    if (value != null && !form.dirty()) form.reset({ seconds: "30", notes: value });
  });
  onEscape(() => {
    if (drawer()) setDrawer(false);
    else setDialog(false);
  });
  onDisconnect(() => {
    setShell(false);
    setStatus("Disconnected");
  });
  async function inspect() {
    try {
      const result = await host.ssh.exec("uname -s");
      setStatus(host.decodeText(result.code ? result.stderr : result.stdout).trim());
    } catch (err) {
      setStatus(String(err));
    }
  }

  function controls(width: number) {
    const t = ctx.theme();
    const field = {
      border: t.border,
      background: editorBackground(),
      radius: t.radius.md,
      padding: [8, 2] as [number, number],
    };
    return (
      <ScrollView id="form" gap={16}>
        <Dashboard width={width} gap={16} minColumnWidth={355} maxColumns={2}>
          <Surface key="notes" gap={18}>
            <Row gap={10}>
              <Tile icon="file" color={t.info} />
              <Text size={16} bold>
                Session notes
              </Text>
              <Spacer />
              {form.dirty() && <Label color={t.warning}>Unsaved</Label>}
            </Row>
            <Form form={form} submitLabel="Save notes" resetLabel="Reset" gap={14}>
              <Field label="Timeout in seconds" error={form.errors().seconds}>
                <NumberInput {...field} height={36} {...form.input("seconds")} />
              </Field>
              <Field label="Notes" error={form.errors().notes}>
                <TextArea
                  {...field}
                  height={108}
                  placeholder="Add a note about this session…"
                  {...form.input("notes")}
                />
                <Row>
                  <Label>Plugin storage</Label>
                  <Spacer />
                  <Label>{form.values().notes.length + " / 2000"}</Label>
                </Row>
                <Progress
                  value={Math.min(1, form.values().notes.length / 2000)}
                  background={t.control}
                  color={t.accent}
                  height={3}
                />
              </Field>
            </Form>
          </Surface>
          <Column key="preferences" gap={16}>
            <Surface>
              <Row gap={10}>
                <Tile icon="paint" color={t.purple} />
                <Text bold size={16}>
                  Appearance
                </Text>
              </Row>
              <Row>
                <Switch
                  checked={appearance() === "system" ? !ctx.dark() : appearance() === "light"}
                  onChange={(v) => preview(v ? "light" : "dark")}
                >
                  Light theme
                </Switch>
                <Spacer />
                <Button scale="sm" onClick={() => preview("system")} disabled={appearance() === "system"}>
                  Follow host
                </Button>
              </Row>
              <Column height={86} padding={[12, 4]} background={t.canvas} radius={10}>
                <Ribbon />
              </Column>
              <Label>Interface colors</Label>
              <Row gap={10}>
                {(["accent", "info", "purple", "warning", "danger"] as const).map((tone) => (
                  <Column key={tone} tooltip={tone} height={16} flex radius={5} background={t[tone]} />
                ))}
              </Row>
            </Surface>
            <Surface>
              <Row gap={10}>
                <Tile icon="settings" color={t.accent} />
                <Text size={16} bold>
                  Job defaults
                </Text>
                <Spacer />
                <Checkbox checked={enabled()} onChange={setEnabled}>
                  Enabled
                </Checkbox>
              </Row>
              <Divider background={t.control} />
              <Row>
                <Label>Region</Label>
                <Spacer />
                <Select id="region" items={["West", "East"]} value={region()} onChange={setRegion} />
              </Row>
              <Row gap={12}>
                <Label>Priority</Label>
                <Spacer />
                {["Normal", "High"].map((level) => (
                  <Radio key={level} checked={priority() === level} onChange={() => setPriority(level)}>
                    {level}
                  </Radio>
                ))}
              </Row>
            </Surface>
          </Column>
        </Dashboard>
      </ScrollView>
    );
  }
  return () => {
    const width = ctx.size().width,
      { content: space } = frame(width);
    const body = Workspace({
      width,
      page: tab(),
      navigate: setTab,
      connected: ctx.connected(),
      target: ctx.target,
      status: status(),
      inspect,
      collapsed: collapsed(),
      open: () => {
        setCollapsed(false);
        setShell(true);
      },
      toggle: shell() ? () => setCollapsed(!collapsed()) : undefined,
      get children() {
        return tab() === "Overview"
          ? overview(space, () => {
              json.reset();
              setDrawer(true);
            })
          : tab() === "Insights"
            ? insights(space)
            : tab() === "Data"
              ? data(space, region(), priority())
              : tab() === "Controls"
                ? controls(space)
                : explorer(space);
      },
    });
    const details = (
      <Drawer
        id="service-details"
        title="Service details"
        open={drawer()}
        onClose={() => setDrawer(false)}
        width={Math.min(400, Math.max(280, ctx.size().width - 60))}
        panel={
          drawer() && (
            <Column height={Math.max(260, ctx.size().height - 155)} gap={10}>
              <Row radius={8} background={json.query() ? editorBackground() : undefined}>
                <Search
                  flex
                  id="services-json-filter"
                  placeholder="Search keys and values"
                  value={json.query()}
                  onChange={json.search}
                />
              </Row>
              <JsonViewer
                searchable={false}
                id="services-json"
                value={{
                  region: region(),
                  enabled: enabled(),
                  priority: priority(),
                  services: services.map(({ name, replicas }) => ({ name, replicas, status: "Running" })),
                }}
                state={json}
              />
            </Column>
          )
        }
      >
        {body}
      </Drawer>
    );
    const content = dialog() ? (
      <Stack>
        {details}
        <Confirm
          onCancel={() => setDialog(false)}
          onConfirm={async () => {
            setDialog(false);
            try {
              const saved = form.values();
              await host.storage.put("notes", saved.notes);
              if (form.values() === saved) form.reset(saved);
              setStatus("Saved");
            } catch (err) {
              setStatus(String(err));
            }
          }}
        >
          Save these notes?
        </Confirm>
      </Stack>
    ) : (
      details
    );
    if (!shell()) return content;
    const term = (
      <Terminal
        id={1}
        command="/bin/sh"
        title="Shell"
        visible={!collapsed()}
        onClose={(err) => {
          setShell(false);
          if (err) setStatus(err);
        }}
      />
    );
    return collapsed() ? (
      <Column flex>
        {content}
        {term}
      </Column>
    ) : (
      <VerticalSplit id="terminal-panel" initial={360}>
        {content}
        {term}
      </VerticalSplit>
    );
  };
});
