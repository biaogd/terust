// Babel's universal transform handles TSX. TypeScript checks the component surface here.
export namespace JSX {
  export type Element = import("solid-js").JSX.Element;
  export interface ElementChildrenAttribute {
    children: unknown;
  }
  export interface IntrinsicElements {}
}
