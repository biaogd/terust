import { posix, win32 } from "node:path";

// Keep this in sync with terust_platform::setup_path. The bootstrap token is
// local to the deploying user, independent of custom/test vault locations.
export function invitationDirectory(platform, home, env) {
  if (platform === "darwin") return posix.join(home, "Library/Application Support/Terust Sync");
  if (platform === "linux") {
    const base = posix.isAbsolute(env.XDG_DATA_HOME || "") ? env.XDG_DATA_HOME : posix.join(home, ".local/share");
    return posix.join(base, "terust/sync");
  }
  if (platform === "win32") {
    const base = env.LOCALAPPDATA || "";
    if (!win32.isAbsolute(base) || win32.parse(base).root.length < 3)
      throw new Error("An absolute LOCALAPPDATA directory is required");
    return win32.join(base, "Terust", "sync");
  }
  throw new Error("Unsupported setup platform");
}
