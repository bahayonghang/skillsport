#!/usr/bin/env node
// macOS and Linux artifacts for the GPUI desktop binary (ticket W3-02, spec §7.1, D28):
//
//   macOS universal: cargo-packager .app + .dmg; the .zip (ditto) and .tar.gz (tar) of the .app
//                    are made the same way the 1.x release workflow made them.
//   Linux x86_64 / arm64: cargo-packager .deb + .AppImage; the .rpm comes from
//                    cargo-generate-rpm, because cargo-packager 0.11.8 has no rpm format.
//
// Every artifact is written under the 1.x release name from release-artifacts.mjs.
//
//   macOS (on a macOS runner with both Apple targets installed):
//     cargo build -p skillport-desktop --release --locked --target aarch64-apple-darwin
//     cargo build -p skillport-cli --release --locked --target aarch64-apple-darwin
//     cargo build -p skillport-desktop --release --locked --target x86_64-apple-darwin
//     cargo build -p skillport-cli --release --locked --target x86_64-apple-darwin
//     node scripts/release/build-unix-artifacts.mjs --platform macos
//   Linux (native runner per arch, like 1.x):
//     cargo build -p skillport-desktop --release --locked
//     cargo build -p skillport-cli --release --locked
//     node scripts/release/build-unix-artifacts.mjs --platform linux --arch x86_64|arm64
//
//   Options: --version <semver> (default package.json), --out <dir>, --target-dir <cargo target>,
//   --dry-run (print the plan as JSON; reads nothing but the packaging configs, writes nothing).
//
// Tools are pinned in TOOL_VERSIONS and checked before anything is staged:
//   cargo install --locked cargo-packager --version <v>
//   cargo install --locked cargo-generate-rpm --version <v>   (Linux only)
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { linuxReleaseAssetNames, macosReleaseAssetNames } from "./release-artifacts.mjs";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(SCRIPT_DIR, "..", "..");

export const TOOL_VERSIONS = Object.freeze({ cargoPackager: "0.11.8", cargoGenerateRpm: "0.21.1" });

const BINARIES = Object.freeze([
  { source: "skillport", name: "skillport" },
  { source: "skillport-cli", name: "skillport-cli" },
]);

const LINUX_ARCHES = Object.freeze({
  x86_64: { triple: "x86_64-unknown-linux-gnu", deb: "amd64", appImage: "x86_64", rpm: "x86_64" },
  arm64: { triple: "aarch64-unknown-linux-gnu", deb: "arm64", appImage: "aarch64", rpm: "aarch64" },
});
const MACOS_SLICES = Object.freeze(["aarch64-apple-darwin", "x86_64-apple-darwin"]);
const MACOS_TRIPLE = "universal-apple-darwin";

// Libraries the binary dlopen()s at run time. `--auto-req builtin` (ldd) only sees linked ones.
const RPM_DLOPEN_REQUIRES = Object.freeze({
  "libwayland-client.so.0()(64bit)": "*",
  "libvulkan.so.1()(64bit)": "*",
});

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

/** Semver -> rpm `Version` (no `-`), the conversion tauri-bundler 2.11.0 applied for 1.x. */
export function rpmVersion(version) {
  const match = /^(\d+\.\d+\.\d+)(?:-([0-9A-Za-z.-]+))?(?:\+([0-9A-Za-z.-]+))?$/.exec(version);
  if (!match) throw new Error(`Not a semver version: ${version}`);
  const [, core, pre, build] = match;
  return `${core}${pre ? `~${pre.replaceAll("-", ".")}` : ""}${build ? `+${build.replaceAll("-", ".")}` : ""}`;
}

/** Fails unless `output` (a `--version` line) reports exactly `expected` for `tool`. */
export function checkToolVersion(output, tool, expected) {
  const actual = new RegExp(`^${tool} (\\S+)`, "m").exec(output)?.[1];
  if (actual !== expected) {
    throw new Error(
      `${tool} ${expected} is required, found ${actual ?? "none"}; run: cargo install --locked ${tool} --version ${expected}`,
    );
  }
}

// ---------------------------------------------------------------------------- TOML

const tomlString = (value) => JSON.stringify(String(value));
const tomlKey = (key) => (/^[A-Za-z0-9_-]+$/.test(key) ? key : tomlString(key));

function tomlValue(value) {
  if (Array.isArray(value)) return `[${value.map(tomlValue).join(", ")}]`;
  if (value && typeof value === "object") {
    return `{ ${Object.entries(value)
      .map(([key, item]) => `${tomlKey(key)} = ${tomlValue(item)}`)
      .join(", ")} }`;
  }
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return tomlString(value);
}

const isTable = (item) => item && typeof item === "object" && !Array.isArray(item);

function tomlTable(table, keyPath, lines) {
  const entries = Object.entries(table);
  const scalars = entries.filter(([, item]) => !isTable(item));
  if (keyPath.length > 0 && scalars.length > 0) {
    if (lines.length > 0) lines.push("");
    lines.push(`[${keyPath.map(tomlKey).join(".")}]`);
  }
  for (const [key, item] of scalars) lines.push(`${tomlKey(key)} = ${tomlValue(item)}`);
  for (const [key, item] of entries.filter(([, entry]) => isTable(entry))) tomlTable(item, [...keyPath, key], lines);
}

/** Minimal TOML writer: keys first, then one dotted `[table]` per nested plain object (arrays inline). */
export function toToml(value) {
  const lines = [];
  tomlTable(value, [], lines);
  return `${lines.join("\n")}\n`;
}

// ---------------------------------------------------------------------------- plan

/** Width and height from a PNG IHDR chunk. */
function pngSize(file) {
  const header = fs.readFileSync(file).subarray(0, 24);
  if (header.toString("latin1", 12, 16) !== "IHDR") throw new Error(`${file} is not a PNG`);
  return { width: header.readUInt32BE(16), height: header.readUInt32BE(20) };
}

/** cargo-packager's deb icon path for a PNG: `<w>x<h>[@2]/apps/<bin>.png` (`@2x` in the name = HiDPI). */
function hicolorIconDest(file, binaryName) {
  const { width, height } = pngSize(file);
  const hidpi = path.basename(file).includes("@2x") ? "@2" : "";
  return `/usr/share/icons/hicolor/${width}x${height}${hidpi}/apps/${binaryName}.png`;
}

/** The committed packager config with every path made absolute (relative paths are relative to it). */
function loadPackagerConfig(repoRoot, platform) {
  const configDir = path.join(repoRoot, "packaging", platform);
  const config = readJson(path.join(configDir, "cargo-packager.json"));
  const resolve = (relative) => path.resolve(configDir, relative);
  const resolveFiles = (files) =>
    files && Object.fromEntries(Object.entries(files).map(([source, dest]) => [resolve(source), dest]));
  const resolved = { ...config, licenseFile: resolve(config.licenseFile), icons: config.icons.map(resolve) };
  if (config.resources) {
    resolved.resources = config.resources.map(resolve);
  }
  if (config.macos?.infoPlistPath) {
    resolved.macos = { ...config.macos, infoPlistPath: resolve(config.macos.infoPlistPath) };
  }
  if (config.deb) {
    resolved.deb = { ...config.deb, desktopTemplate: resolve(config.deb.desktopTemplate), files: resolveFiles(config.deb.files) };
  }
  if (config.appimage) resolved.appimage = { ...config.appimage, files: resolveFiles(config.appimage.files) };
  return resolved;
}

function rpmMetadataFor(config, version, binDir) {
  const mainBinary = config.binaries.find((binary) => binary.main).path;
  const assets = [
    ...config.binaries.map((binary) => ({
      source: path.join(binDir, binary.path),
      dest: `/usr/bin/${binary.path}`,
      mode: "755",
    })),
    { source: config.deb.desktopTemplate, dest: `/usr/share/applications/${mainBinary}.desktop`, mode: "644" },
    ...Object.entries(config.deb.files).map(([source, dest]) => ({ source, dest, mode: "644" })),
    ...config.icons.map((icon) => ({ source: icon, dest: hicolorIconDest(icon, mainBinary), mode: "644" })),
  ];
  return {
    name: config.deb.packageName,
    version: rpmVersion(version),
    release: "1",
    license: "Apache-2.0",
    summary: config.description,
    description: config.longDescription,
    url: config.homepage,
    vendor: config.publisher,
    assets,
    requires: { ...RPM_DLOPEN_REQUIRES },
  };
}

/** The stand-in Cargo.toml cargo-generate-rpm reads: `[package]` plus the generate-rpm table. */
export function rpmManifestToml(plan) {
  const { rpmMetadata } = plan;
  return toToml({
    package: {
      name: rpmMetadata.name,
      version: plan.version,
      license: rpmMetadata.license,
      description: rpmMetadata.summary,
      metadata: { "generate-rpm": rpmMetadata },
    },
  });
}

/**
 * Everything one packaging run does, as data: binaries to stage, configs to write, commands to
 * run in order, and the packager outputs to copy under their release names.
 */
export function planUnixPackaging({ platform, arch, version, outDir, targetDir, repoRoot = REPO_ROOT }) {
  if (platform !== "macos" && platform !== "linux") {
    throw new Error(`--platform must be macos or linux, got ${platform}.`);
  }
  const cargoTarget = targetDir ?? path.join(repoRoot, "target");
  const out = outDir ?? path.join(cargoTarget, "release", "bundle", platform);
  const config = loadPackagerConfig(repoRoot, platform);

  if (platform === "macos") {
    if (arch !== undefined && arch !== "universal") {
      throw new Error(`macOS is packaged as one universal binary; --arch must be universal, got ${arch}.`);
    }
    const workDir = path.join(cargoTarget, "unix-packaging", "macos-universal");
    const binDir = path.join(workDir, "bin");
    const packagerOut = path.join(workDir, "out");
    const names = macosReleaseAssetNames(version);
    const app = path.join(packagerOut, `${config.productName}.app`);
    const packagerConfigPath = path.join(workDir, "cargo-packager.json");
    return {
      platform,
      arch: "universal",
      targetTriple: MACOS_TRIPLE,
      version,
      workDir,
      outDir: out,
      stage: BINARIES.map((binary) => ({
        output: path.join(binDir, binary.name),
        inputs: MACOS_SLICES.map((triple) => path.join(cargoTarget, triple, "release", binary.source)),
      })),
      packagerConfigPath,
      packagerConfig: { ...config, version, targetTriple: MACOS_TRIPLE, binariesDir: binDir, outDir: packagerOut },
      commands: [
        { command: "cargo", args: ["packager", "--config", packagerConfigPath] },
        { command: "ditto", args: ["-c", "-k", "--keepParent", app, path.join(out, names.zip)] },
        { command: "tar", args: ["-C", packagerOut, "-czf", path.join(out, names.tarGz), path.basename(app)] },
      ],
      outputs: {
        dmg: { from: path.join(packagerOut, `${config.productName}_${version}_universal.dmg`), to: path.join(out, names.dmg) },
      },
    };
  }

  const linuxArch = LINUX_ARCHES[arch];
  if (!linuxArch) throw new Error(`Linux --arch must be x86_64 or arm64, got ${arch}.`);
  const workDir = path.join(cargoTarget, "unix-packaging", `linux-${arch}`);
  const binDir = path.join(workDir, "bin");
  const packagerOut = path.join(workDir, "out");
  const names = linuxReleaseAssetNames(version, arch);
  const mainBinary = config.binaries.find((binary) => binary.main).path;
  const packagerConfigPath = path.join(workDir, "cargo-packager.json");
  // cargo-generate-rpm 0.21.1 takes --package as a directory and reads <dir>/Cargo.toml without
  // running cargo. A manifest written there carries the rpm metadata, so no crate manifest has to.
  const rpmDir = path.join(workDir, "rpm");
  return {
    platform,
    arch,
    targetTriple: linuxArch.triple,
    version,
    workDir,
    outDir: out,
    // Native build per arch (as 1.x did), so the binaries are in <target>/release.
    stage: BINARIES.map((binary) => ({
      output: path.join(binDir, binary.name),
      inputs: [path.join(cargoTarget, "release", binary.source)],
    })),
    packagerConfigPath,
    packagerConfig: { ...config, version, targetTriple: linuxArch.triple, binariesDir: binDir, outDir: packagerOut },
    rpmManifestPath: path.join(rpmDir, "Cargo.toml"),
    rpmMetadata: rpmMetadataFor(config, version, binDir),
    commands: [
      { command: "cargo", args: ["packager", "--config", packagerConfigPath] },
      {
        command: "cargo",
        args: [
          "generate-rpm",
          "--package",
          rpmDir,
          "--arch",
          linuxArch.rpm,
          "--auto-req",
          "builtin",
          "--payload-compress",
          "gzip",
          "--output",
          path.join(out, names.rpm),
        ],
      },
    ],
    outputs: {
      deb: { from: path.join(packagerOut, `${mainBinary}_${version}_${linuxArch.deb}.deb`), to: path.join(out, names.deb) },
      appImage: {
        from: path.join(packagerOut, `${mainBinary}_${version}_${linuxArch.appImage}.AppImage`),
        to: path.join(out, names.appImage),
      },
    },
  };
}

// ---------------------------------------------------------------------------- run

function runCommand(command, args, options = {}) {
  const result = spawnSync(command, args, { stdio: options.capture ? "pipe" : "inherit", encoding: "utf8", cwd: options.cwd });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(" ")} exited with ${result.status}${options.capture ? `: ${result.stderr}` : ""}`);
  }
  return result.stdout ?? "";
}

/** Matches cargo-packager 0.11.8's Linux AppRun cache path (`dirs::cache_dir()/.cargo-packager/AppImage/AppRun-<arch>`). */
export function linuxCachedAppRunPath(plan, { env = process.env, homeDir = os.homedir() } = {}) {
  if (plan.platform !== "linux") return null;
  const linuxArch = LINUX_ARCHES[plan.arch];
  if (!linuxArch) return null;
  const xdgCache = env.XDG_CACHE_HOME;
  const cacheRoot =
    xdgCache && path.isAbsolute(xdgCache)
      ? xdgCache
      : homeDir
        ? path.join(homeDir, ".cache")
        : plan.packagerConfig.outDir;
  return path.join(cacheRoot, ".cargo-packager", "AppImage", `AppRun-${linuxArch.appImage}`);
}

function ensureAppRunExecutable(appRunPath) {
  if (!appRunPath || !fs.existsSync(appRunPath)) return false;
  const mode = fs.statSync(appRunPath).mode & 0o777;
  if ((mode & 0o755) === 0o755) return false;
  fs.chmodSync(appRunPath, mode | 0o755);
  return true;
}

/** Execute a plan from planUnixPackaging. `run(command, args, options)` is injectable for tests. */
export function buildUnixArtifacts(
  plan,
  { run = runCommand, repoRoot = REPO_ROOT, env = process.env, homeDir = os.homedir() } = {},
) {
  checkToolVersion(run("cargo", ["packager", "--version"], { capture: true }), "cargo-packager", TOOL_VERSIONS.cargoPackager);
  if (plan.rpmMetadata) {
    checkToolVersion(
      run("cargo", ["generate-rpm", "--version"], { capture: true }),
      "cargo-generate-rpm",
      TOOL_VERSIONS.cargoGenerateRpm,
    );
  }
  for (const input of plan.stage.flatMap((item) => item.inputs)) {
    if (!fs.existsSync(input)) throw new Error(`${input} not found; build it first (see the header of this script).`);
  }

  fs.rmSync(plan.workDir, { recursive: true, force: true });
  for (const item of plan.stage) {
    fs.mkdirSync(path.dirname(item.output), { recursive: true });
    if (item.inputs.length > 1) run("lipo", ["-create", ...item.inputs, "-output", item.output]);
    else fs.copyFileSync(item.inputs[0], item.output);
    fs.chmodSync(item.output, 0o755);
  }
  fs.writeFileSync(plan.packagerConfigPath, `${JSON.stringify(plan.packagerConfig, null, 2)}\n`);
  if (plan.rpmMetadata) {
    fs.mkdirSync(path.dirname(plan.rpmManifestPath), { recursive: true });
    fs.writeFileSync(plan.rpmManifestPath, rpmManifestToml(plan));
  }
  fs.mkdirSync(plan.outDir, { recursive: true });

  const appRunPath = linuxCachedAppRunPath(plan, { env, homeDir });
  ensureAppRunExecutable(appRunPath);

  // cargo generate-rpm resolves --package from the workspace, so commands run at the repo root.
  for (const step of plan.commands) {
    const isLinuxPackager =
      plan.platform === "linux" && step.command === "cargo" && step.args[0] === "packager";
    if (!isLinuxPackager) {
      run(step.command, step.args, { cwd: repoRoot });
      continue;
    }
    try {
      run(step.command, step.args, { cwd: repoRoot });
    } catch (error) {
      // cargo-packager 0.11.8 caches downloaded AppRun-<arch> with mode 0764
      // (becoming 0744 after cp under umask 0022), which modern appimagetool
      // rejects (requires >= 0755). Once cached, cargo-packager reuses it
      // without overwriting permissions, so fixing it to 0755 and retrying once
      // produces a valid AppImage without patching upstream cargo-packager.
      if (!ensureAppRunExecutable(appRunPath)) throw error;
      console.warn(`[unix-packaging] Fixed ${appRunPath} permissions to 0755; retrying cargo packager once.`);
      run(step.command, step.args, { cwd: repoRoot });
    }
  }
  for (const output of Object.values(plan.outputs)) {
    if (!fs.existsSync(output.from)) throw new Error(`expected packager output ${output.from} is missing`);
    fs.copyFileSync(output.from, output.to);
  }
  const names =
    plan.platform === "macos"
      ? macosReleaseAssetNames(plan.version)
      : linuxReleaseAssetNames(plan.version, plan.arch);
  const built = Object.values(names).map((name) => path.join(plan.outDir, name));
  const missing = built.filter((file) => !fs.existsSync(file));
  if (missing.length > 0) throw new Error(`missing release assets: ${missing.join(", ")}`);
  return built;
}

export function parseArgs(argv, repoRoot = REPO_ROOT) {
  const options = { dryRun: false };
  for (let index = 0; index < argv.length; index += 1) {
    const flag = argv[index];
    if (flag === "--dry-run") {
      options.dryRun = true;
      continue;
    }
    const value = argv[index + 1];
    if (value === undefined || value.startsWith("--")) throw new Error(`${flag} needs a value`);
    index += 1;
    if (flag === "--platform") options.platform = value;
    else if (flag === "--arch") options.arch = value;
    else if (flag === "--version") options.version = value.replace(/^v/, "");
    else if (flag === "--out") options.outDir = path.resolve(value);
    else if (flag === "--target-dir") options.targetDir = path.resolve(value);
    else throw new Error(`Unknown argument: ${flag}`);
  }
  options.version ??= readJson(path.join(repoRoot, "package.json")).version;
  return options;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    const options = parseArgs(process.argv.slice(2));
    const plan = planUnixPackaging(options);
    if (options.dryRun) {
      console.log(JSON.stringify(plan, null, 2));
    } else {
      for (const file of buildUnixArtifacts(plan)) console.log(`[${plan.platform}] ${file}`);
    }
  } catch (error) {
    console.error(`[unix-packaging] ${error.message}`);
    process.exitCode = 1;
  }
}
