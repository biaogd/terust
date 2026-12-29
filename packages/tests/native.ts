import { createPatchWriter, type Bindings } from "../solid/patch";
import type { Element } from "../ui";
import type { Patch } from "../protocol";

// Exercise one native control through the same writer as Solid's widget bindings.
export function renderer() {
  const writer = createPatchWriter();
  let previous: Element | undefined, bindings: Bindings | undefined;
  return {
    dispatch: writer.dispatch,
    update(next: Element) {
      const patches: Patch[] = [];
      bindings = writer.widget(patches, [], next, previous, bindings);
      writer.finish();
      previous = next;
      return patches;
    },
  };
}
