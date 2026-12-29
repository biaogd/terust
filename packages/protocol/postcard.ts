import { layouts, type Frame, type Patch, type Message, type Sample, type Style } from "./index";

// Closed ABI, generated field order. Only host messages are decoded here.
// The host independently validates every outbound frame and permission.
type Layout = string | readonly Layout[];
const schema: Record<string, Layout> = layouts;
const limit = 2 * 1024 * 1024;

export function text(bytes: ArrayLike<number>): string {
  // Command output is often entirely ASCII. Decode in bounded native calls
  // to avoid repeatedly copying a growing string in the interpreter.
  if (bytes instanceof Uint8Array && bytes.length >= 256) {
    const parts: string[] = [];
    for (let i = 0; i < bytes.length; ) {
      let end = Math.min(i + 1024, bytes.length);
      // Leave a partial multibyte sequence for the next chunk.
      if (end < bytes.length) {
        let split = end;
        while (split > end - 3 && (bytes[split] & 192) === 128) split--;
        if (bytes[split] >= 194 && bytes[split] <= 244) end = split;
      }
      const chunk = bytes.subarray(i, end);
      const ascii = String.fromCharCode.apply(null, chunk as unknown as number[]);
      parts.push(/[^\x00-\x7f]/.test(ascii) ? decodeUTF8(chunk) : ascii);
      i = end;
    }
    return parts.join("");
  }
  return decodeUTF8(bytes);
}
function decodeUTF8(bytes: ArrayLike<number>) {
  let s = "";
  for (let i = 0; i < bytes.length; ) {
    let c = bytes[i++];
    if (c < 128) {
      s += String.fromCharCode(c);
      continue;
    }
    let n = c >= 240 ? 3 : c >= 224 ? 2 : 1;
    if (c < 194 || c > 244) {
      s += "�";
      continue;
    }
    let min = [0, 128, 2048, 65536][n];
    c &= 63 >> n;
    while (n && (bytes[i] & 192) === 128) {
      c = c * 64 + (bytes[i++] & 63);
      n--;
    }
    s += n || c < min || c > 0x10ffff || (c >= 0xd800 && c <= 0xdfff) ? "�" : String.fromCodePoint(c);
  }
  return s;
}

export function decode(input: ArrayBuffer): Message {
  const data = new DataView(input);
  let pos = 0;
  const byte = () => data.getUint8(pos++);
  function uint() {
    let n = 0,
      scale = 1,
      b;
    do {
      b = byte();
      n += (b & 127) * scale;
      scale *= 128;
    } while (b >= 128);
    if (!Number.isSafeInteger(n)) throw Error("Unsafe integer");
    return n;
  }
  function read(type: Layout): any {
    if (typeof type === "string") {
      switch (type) {
        case "unit":
          return null;
        case "u8":
          return byte();
        case "u16":
        case "u32":
        case "u64":
        case "usize":
          return uint();
        case "bool":
          return !!byte();
        case "f32":
          pos += 4;
          return data.getFloat32(pos - 4, true);
        case "bytes": {
          const len = uint();
          pos += len;
          return new Uint8Array(input, pos - len, len);
        }
        case "String": {
          const len = uint();
          pos += len;
          return text(new Uint8Array(input, pos - len, len));
        }
        default:
          return read(schema[type]);
      }
    }
    switch (type[0]) {
      case "opt":
        return byte() ? read(type[1]) : null;
      case "vec": {
        const len = uint();
        if (type[1] === "u8") {
          pos += len;
          return Array.from(new Uint8Array(input, pos - len, len));
        }
        return Array.from({ length: len }, () => read(type[1]));
      }
      case "tuple":
        return type.slice(1).map(read);
      case "enum": {
        const variant = type[1 + uint()];
        return variant.length === 1 ? variant[0] : { [String(variant[0])]: read(variant[1]) };
      }
      case "struct": {
        const obj: Record<string, unknown> = {};
        for (let i = 1; i < type.length; i++) obj[String(type[i][0])] = read(type[i][1]);
        return obj;
      }
      default:
        throw Error("Unknown layout");
    }
  }
  const event = read("Message");
  if (pos !== input.byteLength) throw Error("Trailing message bytes");
  return event;
}

// Keep the fast path checked against the generated Postcard field order.
type SampleLayout = readonly [
  "struct",
  readonly ["id", "u64"],
  readonly ["x", "f32"],
  readonly ["values", readonly ["vec", readonly ["opt", "f32"]]],
  readonly ["gap", "bool"],
  readonly ["label", "String"],
];
layouts.Sample satisfies SampleLayout;

// A theme switch can touch every visible node in one frame. Avoid walking
// the schema for every path index and patch field in the interpreter.
layouts.Patch satisfies readonly [
  "struct",
  readonly ["path", readonly ["vec", "usize"]],
  readonly ["children", "usize"],
  readonly ["order", readonly ["vec", readonly ["opt", "usize"]]],
  readonly ["kind", "Kind"],
  readonly ["style", "Style"],
  readonly ["press", readonly ["opt", "Token"]],
  readonly ["context", readonly ["opt", "Token"]],
  readonly ["clipboard", readonly ["opt", "String"]],
];

// Dense tables send a style on every new row, cell and text patch. Keep
// the direct writer coupled to the generated field order and scalar types.
type OptField<K, T> = readonly [K, readonly ["opt", T]];
type BoolField<K> = readonly [K, "bool"];
type Pair = readonly ["tuple", "f32", "f32"];
layouts.Style satisfies readonly [
  "struct",
  OptField<"width", "f32">,
  OptField<"height", "f32">,
  BoolField<"flex">,
  BoolField<"center">,
  BoolField<"align_start">,
  readonly ["padding", Pair],
  readonly ["gap", "f32"],
  readonly ["radius", "f32"],
  OptField<"background", "u32">,
  OptField<"color", "u32">,
  OptField<"hover", "u32">,
  OptField<"size", "f32">,
  BoolField<"wrap">,
  BoolField<"bold">,
  BoolField<"mono">,
  OptField<"border", "u32">,
  OptField<"scroll", "String">,
  OptField<"position", Pair>,
  BoolField<"drag">,
  OptField<"tooltip", "String">,
];

export function encode(frame: Frame): ArrayBuffer {
  let buf = new Uint8Array(512),
    view = new DataView(buf.buffer),
    pos = 0;
  function room(n: number) {
    if (pos + n <= buf.length) return;
    if (pos + n > limit) throw Error("Frame exceeds 2 MiB");
    const next = new Uint8Array(Math.max(buf.length * 2, pos + n));
    next.set(buf);
    buf = next;
    view = new DataView(buf.buffer);
  }
  function byte(x: number) {
    room(1);
    buf[pos++] = x;
  }
  function uint(x: number, max = Number.MAX_SAFE_INTEGER) {
    if (!Number.isSafeInteger(x) || x < 0 || x > max) throw Error("Invalid integer " + x);
    while (x >= 128) {
      byte((x & 127) | 128);
      x = Math.floor(x / 128);
    }
    byte(x);
  }
  function string(s: string) {
    // Reserve a byte for short UTF-8 lengths, grow only for longer strings.
    const start = pos;
    byte(0);
    room(s.length);
    for (let i = 0; i < s.length; i++) {
      let c = s.charCodeAt(i);
      if (c < 128) {
        buf[pos++] = c;
        continue;
      }
      if (c >= 0xd800 && c <= 0xdbff) {
        c = s.codePointAt(i)!;
        if (c > 65535) i++;
      }
      room(4 + s.length - i);
      if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
      if (c < 2048) byte(192 | (c >> 6));
      else {
        if (c < 65536) byte(224 | (c >> 12));
        else {
          byte(240 | (c >> 18));
          byte(128 | ((c >> 12) & 63));
        }
        byte(128 | ((c >> 6) & 63));
      }
      byte(128 | (c & 63));
    }
    const len = pos - start - 1;
    if (len < 128) buf[start] = len;
    else {
      const extra = len < 16384 ? 1 : 2;
      room(extra);
      buf.copyWithin(start + 1 + extra, start + 1, pos);
      pos = start;
      uint(len);
      pos += len;
    }
  }
  function float(v: number) {
    room(4);
    view.setFloat32(pos, v, true);
    pos += 4;
  }
  function optionalFloat(v: number | null) {
    byte(v == null ? 0 : 1);
    if (v != null) float(v);
  }
  function optionalColor(v: number | null) {
    byte(v == null ? 0 : 1);
    if (v != null) uint(v, 0xffffffff);
  }
  function optionalString(v: string | null) {
    byte(v == null ? 0 : 1);
    if (v != null) string(v);
  }
  function style(v: Style) {
    optionalFloat(v.width);
    optionalFloat(v.height);
    byte(v.flex ? 1 : 0);
    byte(v.center ? 1 : 0);
    byte(v.align_start ? 1 : 0);
    float(v.padding[0]);
    float(v.padding[1]);
    float(v.gap);
    float(v.radius);
    optionalColor(v.background);
    optionalColor(v.color);
    optionalColor(v.hover);
    optionalFloat(v.size);
    byte(v.wrap ? 1 : 0);
    byte(v.bold ? 1 : 0);
    byte(v.mono ? 1 : 0);
    optionalColor(v.border);
    optionalString(v.scroll);
    byte(v.position == null ? 0 : 1);
    if (v.position != null) {
      float(v.position[0]);
      float(v.position[1]);
    }
    byte(v.drag ? 1 : 0);
    optionalString(v.tooltip);
  }
  function sample(v: Sample) {
    uint(v.id);
    float(v.x);
    uint(v.values.length);
    room(5 * v.values.length + 1);
    for (let i = 0; i < v.values.length; i++) {
      const value = v.values[i];
      if (value == null) {
        buf[pos++] = 0;
        continue;
      }
      buf[pos++] = 1;
      view.setFloat32(pos, value, true);
      pos += 4;
    }
    buf[pos++] = v.gap ? 1 : 0;
    string(v.label);
  }
  function patch(p: Patch) {
    uint(p.path.length);
    for (let i = 0; i < p.path.length; i++) uint(p.path[i], 0xffffffff);
    uint(p.children, 0xffffffff);
    uint(p.order.length);
    for (const slot of p.order) {
      byte(slot == null ? 0 : 1);
      if (slot != null) uint(slot, 0xffffffff);
    }
    write("Kind", p.kind);
    style(p.style);
    byte(p.press == null ? 0 : 1);
    if (p.press != null) write("Token", p.press);
    byte(p.context == null ? 0 : 1);
    if (p.context != null) write("Token", p.context);
    optionalString(p.clipboard);
  }
  function write(type: Layout, v: any): void {
    if (typeof type === "string") {
      switch (type) {
        case "unit":
          return;
        case "Patch":
          return patch(v);
        case "Style":
          return style(v);
        case "Sample":
          return sample(v);
        case "bytes":
          uint(v.length);
          room(v.length);
          buf.set(v, pos);
          pos += v.length;
          return;
        case "String":
          return string(v);
        case "bool":
          return byte(v ? 1 : 0);
        case "u8":
          if (!Number.isInteger(v) || v < 0 || v > 255) throw Error("Invalid byte");
          return byte(v);
        case "u16":
          return uint(v, 65535);
        case "u32":
        case "usize":
          return uint(v, 0xffffffff);
        case "u64":
          return uint(v);
        case "f32":
          return float(v);
        default:
          return write(schema[type], v);
      }
    }
    switch (type[0]) {
      case "opt":
        byte(v == null ? 0 : 1);
        if (v != null) write(type[1], v);
        return;
      case "vec":
        uint(v.length);
        for (const x of v) write(type[1], x);
        return;
      case "tuple":
        for (let i = 1; i < type.length; i++) write(type[i], v[i - 1]);
        return;
      case "struct":
        for (let i = 1; i < type.length; i++) write(type[i][1], v[String(type[i][0])]);
        return;
      case "enum": {
        const key = typeof v === "string" ? v : Object.keys(v)[0];
        for (let i = 1; i < type.length; i++) {
          const variant = type[i];
          if (variant[0] === key) {
            uint(i - 1);
            if (variant.length > 1) write(variant[1], v[key]);
            return;
          }
        }
        throw Error("Unknown variant " + key);
      }
      default:
        throw Error("Unknown layout");
    }
  }
  write("Frame", frame);
  return buf.buffer.slice(0, pos);
}
