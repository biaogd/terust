// Built against the installed tarballs in a standalone Solid project.
import { Show, createSignal } from "solid-js";
import {
  Button,
  Column,
  DataTable,
  Drawer,
  Form,
  JsonViewer,
  Text,
  createForm,
  createJsonViewer,
  render,
} from "@terust/solid";

render(() => {
  const [active, setActive] = createSignal(false);
  const form = createForm({ initial: { name: "first" }, onSubmit() {} });
  const tree = createJsonViewer();
  function change() {
    setActive(true);
    form.set("name", "second");
    tree.search("match");
  }
  return (
    <Column>
      <Button onClick={change}>Change</Button>
      <Drawer
        id="drawer"
        open
        title="Test"
        onClose={() => setActive(false)}
        panel={
          <Form form={form}>
            <Text>Form {form.values().name}</Text>
            <Show when={active()}>
              <Text>Visible</Text>
            </Show>
          </Form>
        }
        footer={<Text>Query {tree.query()}</Text>}
      >
        <DataTable
          id="rows"
          width={400}
          rows={[1]}
          rowKey={(id) => id}
          columns={[
            {
              id: "id",
              title: "Row",
              cell: (id) => (
                <Text>
                  Cell {id} {form.values().name}
                </Text>
              ),
            },
          ]}
        />
      </Drawer>
      <JsonViewer id="json" state={tree} value={{ match: "found", extra: "other" }} />
    </Column>
  );
});
