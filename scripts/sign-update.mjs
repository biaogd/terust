import { createPrivateKey, createPublicKey, sign, verify as verifySignature } from "node:crypto";
import { readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { checkVersion, verify } from "./release.mjs";
import { files } from "./release-assets.mjs";

export function signUpdate(dir, tag, mode, pem, expectedKey) {
  const version = tag.slice(1);
  checkVersion(version, tag, "1");
  const names = ["macos", "win32", "linux"].flatMap(kind => files(version, kind, mode));
  verify(dir, names);
  const key = createPrivateKey(pem);
  const pub = createPublicKey(key);
  if (key.asymmetricKeyType !== "ed25519" ||
      pub.export({ type: "spki", format: "der" }).subarray(-32).toString("hex") !== expectedKey) {
    throw new Error("Update signing key does not match the desktop public key");
  }
  const hashes = new Map(readFileSync(join(dir, "SHA256SUMS"), "utf8").trim().split("\n")
    .map(line => [line.slice(66), line.slice(0, 64)]));
  const packages = names.filter(name => /\.(dmg|exe|deb)$/.test(name) ||
    name === `Terust-${version}-Linux-amd64.tar.gz`).map(name => ({
    name, size: statSync(join(dir, name)).size, sha256: hashes.get(name),
  }));
  const notes = readFileSync(join(dir, "RELEASE-NOTES.md"), "utf8").slice(0, 12000);
  const bytes = Buffer.from(JSON.stringify({ app: "dev.terust.desktop", version, packages, notes }));
  const signature = sign(null, bytes, key);
  if (bytes.length > 128 * 1024 || !verifySignature(null, bytes, pub, signature)) {
    throw new Error("Update metadata verification failed");
  }
  writeFileSync(join(dir, "update.json"), bytes, { flag: "wx" });
  writeFileSync(join(dir, "update.sig"), signature, { flag: "wx" });
}

if (import.meta.main) {
  const [dir, tag, mode] = process.argv.slice(2);
  const expected = readFileSync(new URL("./update-public.hex", import.meta.url), "utf8").trim();
  signUpdate(dir, tag, mode, process.env.TERUST_UPDATE_SIGNING_KEY, expected);
}
