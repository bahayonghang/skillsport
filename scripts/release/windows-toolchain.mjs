// The NSIS and WiX toolsets the Windows installer builds use (ticket W3-01).
//
// Both are reused from the tauri CLI's tool cache (%LOCALAPPDATA%\tauri),
// which downloaded them with tauri-bundler's own hash checks. Nothing is
// downloaded here. NSIS_PATH / WIX_PATH point at another copy, for example the
// WiX 3.14.1 toolset the GitHub windows-2022 image ships (%WIX%bin).
import crypto from "node:crypto";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

/** Hashes tauri-bundler 2.11.0 verifies before it uses its cached NSIS. */
export const NSIS_TOOLSET = Object.freeze({
  directory: "NSIS-3.13",
  nsisExeSha1: "6D45D4E8CCF18FE1FDAC9164058F356102A2ECF2",
});
export const NSIS_TAURI_UTILS = Object.freeze({
  directory: path.join("NSIS-plugins", "nsis_tauri_utils-0.6.1", "Plugins"),
  target: "x86-unicode",
  filename: "nsis_tauri_utils.dll",
  sha256: "FC918620B9B0CF5166BF2D341E961C60A10B27161F668225E6BFF41E5371A8B9",
});

/**
 * WiX 3.14.1 (wix3141rtm), the toolset tauri-bundler 2.11.0 downloads
 * (`WIX_URL`, SHA-256 6ac824e1…3d31 of the zip). tauri-bundler 2.11.0 caches
 * it as `WixTools-3.14.1`; older tauri CLIs used `WixTools314`.
 */
export const WIX_TOOLSET = Object.freeze({
  directories: ["WixTools-3.14.1", "WixTools314"],
  version: "3.14.1",
  requiredFiles: [
    "candle.exe",
    "candle.exe.config",
    "darice.cub",
    "light.exe",
    "light.exe.config",
    "wconsole.dll",
    "winterop.dll",
    "wix.dll",
    "WixUIExtension.dll",
    "WixUtilExtension.dll",
  ],
});

function hashFile(file, algorithm) {
  return crypto.createHash(algorithm).update(fs.readFileSync(file)).digest("hex").toUpperCase();
}

function tauriToolsDir(env) {
  return path.join(env.LOCALAPPDATA ?? "", "tauri");
}

/** Locate makensis and the nsis_tauri_utils plugin, verifying their hashes. */
export function resolveNsisToolchain(env = process.env) {
  const tauriTools = tauriToolsDir(env);
  const nsisDir = env.NSIS_PATH ?? path.join(tauriTools, NSIS_TOOLSET.directory);
  const makensis = path.join(nsisDir, "makensis.exe");
  if (!fs.existsSync(makensis)) {
    throw new Error(
      `makensis.exe not found in ${nsisDir}. Run a 1.x \`pnpm tauri build\` once so the tauri CLI caches NSIS 3.13, or set NSIS_PATH.`,
    );
  }
  if (!env.NSIS_PATH) {
    const nsisExe = path.join(nsisDir, "NSIS.exe");
    if (hashFile(nsisExe, "sha1") !== NSIS_TOOLSET.nsisExeSha1) {
      throw new Error(`${nsisExe} does not match the NSIS 3.13 hash tauri-bundler 2.11.0 expects`);
    }
  }
  const pluginsPath = path.join(tauriTools, NSIS_TAURI_UTILS.directory, NSIS_TAURI_UTILS.target);
  const pluginDll = path.join(pluginsPath, NSIS_TAURI_UTILS.filename);
  if (!fs.existsSync(pluginDll) || hashFile(pluginDll, "sha256") !== NSIS_TAURI_UTILS.sha256) {
    throw new Error(`${pluginDll} is missing or does not match nsis_tauri_utils 0.6.1`);
  }
  return { makensis, pluginsPath };
}

/** The `candle.exe` banner names the toolset version. */
export function parseWixVersion(banner) {
  return /version (\d+\.\d+\.\d+)\.\d+/i.exec(banner)?.[1];
}

/** Locate a WiX 3.14.1 toolset with every file tauri-bundler requires. */
export function resolveWixToolset(env = process.env, probe = probeCandle) {
  const candidates = env.WIX_PATH
    ? [env.WIX_PATH]
    : [
        ...WIX_TOOLSET.directories.map((name) => path.join(tauriToolsDir(env), name)),
        ...(env.WIX ? [path.join(env.WIX, "bin")] : []),
      ];
  for (const dir of candidates) {
    const missing = WIX_TOOLSET.requiredFiles.filter((file) => !fs.existsSync(path.join(dir, file)));
    if (missing.length > 0) continue;
    const version = parseWixVersion(probe(path.join(dir, "candle.exe")));
    if (version !== WIX_TOOLSET.version) {
      throw new Error(`${dir} has WiX ${version ?? "of unknown version"}; tauri-bundler 2.11.0 uses ${WIX_TOOLSET.version}`);
    }
    return { dir, candle: path.join(dir, "candle.exe"), light: path.join(dir, "light.exe") };
  }
  throw new Error(
    `No WiX ${WIX_TOOLSET.version} toolset found in ${candidates.join(", ") || "(none)"}. Run a 1.x \`pnpm tauri build --bundles msi\` once so the tauri CLI caches it, or set WIX_PATH.`,
  );
}

function probeCandle(candle) {
  const result = spawnSync(candle, ["-?"], { encoding: "utf8" });
  return `${result.stdout ?? ""}${result.stderr ?? ""}`;
}
