const bytes = new TextEncoder();
const LIMIT = 1_500_000;
const keyPattern = /^[A-Za-z0-9_-]{43}$/;
const reply = (data, status = 200) =>
  Response.json(data, {
    status,
    headers: { "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff" },
  });
function check(ok, status = 400) {
  if (!ok) throw new Response(null, { status, headers: { "Cache-Control": "no-store" } });
}
function parse(text) {
  try {
    return JSON.parse(text);
  } catch {
    check(false);
  }
}
function decode(text) {
  try {
    return Uint8Array.from(atob(text.replaceAll("-", "+").replaceAll("_", "/")), (c) =>
      c.charCodeAt(0),
    );
  } catch {
    check(false);
  }
}
async function hash(text) {
  const data = await crypto.subtle.digest("SHA-256", bytes.encode(text));
  return btoa(String.fromCharCode(...new Uint8Array(data)))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replaceAll("=", "");
}
async function verify(id, proof, message) {
  check(
    typeof id === "string" &&
      keyPattern.test(id) &&
      typeof proof === "string" &&
      /^[\w-]{86}$/.test(proof),
    403,
  );
  const key = await crypto.subtle.importKey("raw", decode(id), "Ed25519", false, ["verify"]);
  check(await crypto.subtle.verify("Ed25519", key, decode(proof), bytes.encode(message)), 403);
}
function member(h, id) {
  return h.root === id || Object.hasOwn(parse(h.roster).devices, id);
}
async function authorize(req, h, path) {
  const id = req.headers.get("X-Device"),
    ts = req.headers.get("X-Time");
  check(
    id && member(h, id) && /^\d{10}$/.test(ts) && Math.abs(Date.now() / 1000 - Number(ts)) <= 90,
    403,
  );
  await verify(id, req.headers.get("X-Proof"), `read-v1|${path}|${ts}|${h.root}`);
}
async function commit(req, db, old) {
  check(req.headers.get("Content-Type") === "application/json", 415);
  const setup = req.headers.get("X-Setup");
  if (!old) {
    check(setup && keyPattern.test(setup), 403);
    check(
      await db
        .prepare("SELECT 1 FROM setup WHERE id=1 AND digest=? AND expires>unixepoch()")
        .bind(await hash(setup))
        .first(),
      403,
    );
  }
  const length = Number(req.headers.get("Content-Length"));
  check(length > 0 && length <= LIMIT * 2 + 100000, 413);
  const { header, proof, blob, patch } = parse(await req.text()) ?? {};
  check(typeof header === "string" && bytes.encode(header).length <= 48_000);
  for (const field of [blob, patch]) {
    check(typeof field === "string" && field.length <= LIMIT, 413);
    check(/^[\w-]*$/.test(field));
  }
  check(blob.length >= 54);
  const h = parse(header);
  check(h?.v === 1 && Number.isSafeInteger(h.rev) && typeof h.roster === "string");
  const current = old && parse(old.header);
  const head = await hash(header);
  if (old) {
    check(current.root === h.root, 403);
    if (head === old.head && proof === old.proof) return reply({ head });
    check(h.rev === old.rev + 1 && h.prev === old.head, 409);
  } else {
    check(h.rev === 1 && h.prev === "", 409);
  }
  const roster = parse(h.roster);
  check(roster?.devices && typeof roster.devices === "object" && !Array.isArray(roster.devices));
  const ids = Object.keys(roster.devices);
  check(
    ids.length <= 32 &&
      ids.every((id) => keyPattern.test(id)) &&
      ids.includes(h.owner) &&
      ids.includes(h.writer),
  );
  check(keyPattern.test(h.owner) && !ids.includes(h.root));
  // Device changes require the current owner. Only the recovery key can certify a new owner.
  if (!current || current.owner !== h.owner || current.cert !== h.cert) {
    check(h.generation === (current?.generation ?? 0) + 1, 403);
    await verify(h.root, h.cert, "owner-v1|" + h.generation + "|" + h.owner);
    check(h.writer === h.owner && (!current || current.owner !== h.owner), 403);
  } else {
    check(h.generation === current.generation, 403);
  }
  if (
    !current ||
    current.roster !== h.roster ||
    current.owner !== h.owner ||
    current.grant !== h.grant
  ) {
    check(h.writer === h.owner && !patch, 403);
    await verify(h.owner, h.grant, "roster-v1|" + h.root + "|" + h.roster);
  }
  await verify(h.writer, proof, "head-v1|" + header);
  check(h.digest === (await hash(blob)) && h.delta === (await hash(patch)));
  const statement = old
    ? db
        .prepare(
          "UPDATE vault SET rev=?,head=?,header=?,proof=?,vault_data=? WHERE id=1 AND rev=? AND head=?",
        )
        .bind(h.rev, head, header, proof, blob, old.rev, old.head)
    : db
        .prepare(
          "INSERT OR IGNORE INTO vault SELECT 1,1,?,?,?,? FROM setup WHERE id=1 AND digest=? AND expires>unixepoch()",
        )
        .bind(head, header, proof, blob, await hash(setup));
  const [result] = await db.batch([
    statement,
    db
      .prepare(
        "INSERT OR REPLACE INTO delta SELECT 1,?,? WHERE EXISTS(SELECT 1 FROM vault WHERE head=?)",
      )
      .bind(head, patch, head),
  ]);
  check(result.meta.changes > 0, old ? 409 : 403);
  return reply({ head }, old ? 200 : 201);
}
async function route(req, db) {
  const { pathname, search } = new URL(req.url);
  if (req.method === "GET" && pathname === "/health") {
    await db.prepare("SELECT rev FROM vault WHERE id=1").first();
    return reply({ service: "terust-sync", version: 1 });
  }
  check(pathname === "/v1/vault" && !search, 404);
  check(req.method === "GET" || req.method === "PUT", 405);
  const old = await db.prepare("SELECT rev,head,header,proof FROM vault WHERE id=1").first();
  if (req.method === "PUT") return commit(req, db, old);
  check(old, 404);
  const h = parse(old.header);
  await authorize(req, h, pathname);
  const after = req.headers.get("X-After");
  if (after === old.head) return reply({ header: old.header, proof: old.proof });
  if (after && after === h.prev) {
    const diff = await db
      .prepare("SELECT data FROM delta WHERE id=1 AND head=?")
      .bind(old.head)
      .first();
    if (diff?.data) return reply({ header: old.header, proof: old.proof, patch: diff.data });
  }
  const data = await db
    .prepare("SELECT vault_data FROM vault WHERE id=1 AND head=?")
    .bind(old.head)
    .first();
  check(data, 409);
  return reply({ header: old.header, proof: old.proof, blob: data.vault_data });
}
export default {
  async fetch(request, env) {
    try {
      return await route(request, env.DB);
    } catch (e) {
      return e instanceof Response ? e : reply({ error: "storage unavailable" }, 503);
    }
  },
};
