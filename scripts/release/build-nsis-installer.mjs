#!/usr/bin/env node
// W0-06 packaging spike: build an NSIS installer for the GPUI desktop binary
// from the vendored tauri-bundler 2.11.0 template, without the tauri CLI.
//
// It mirrors tauri-bundler's `build_nsis_app_installer` (template data keys,
// UTF-8 BOM files, makensis flags, output name) and reuses the NSIS 3.13
// toolset and nsis_tauri_utils 0.6.1 plugin that the tauri CLI caches under
// %LOCALAPPDATA%\tauri, after checking the same hashes tauri-bundler checks.
//
// W0 only builds a distinct "skeleton" identity. The real-identity installer
// (product "SkillPort", upgrade path from 1.x) is W3-01, so this script
// refuses that identity. See packaging/windows/README.md.
import crypto from "node:crypto";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { renderNsisTemplate } from "./nsis-template.mjs";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(SCRIPT_DIR, "..", "..");
export const TEMPLATE_DIR = path.join(REPO_ROOT, "packaging", "windows", "nsis");
export const DEFAULT_CONFIG = path.join(REPO_ROOT, "packaging", "windows", "skeleton.json");

/** The 1.x / future 2.0 product identity that only W3-01 may package. */
export const REAL_IDENTITY = Object.freeze({
  productName: "SkillPort",
  identifier: "com.bahayonghang.skillport",
});

/** Hashes tauri-bundler 2.11.0 verifies before it uses its cached toolset. */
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

const ARCH = "x64";
const UTF8_BOM = Buffer.from([0xef, 0xbb, 0xbf]);

/** Refuse the real product identity: W0 must never collide with 1.x. */
export function assertSkeletonIdentity(config) {
  const same = (a, b) => String(a ?? "").trim().toLowerCase() === b.toLowerCase();
  if (same(config.productName, REAL_IDENTITY.productName)) {
    throw new Error(
      `productName "${config.productName}" is the real SkillPort identity; the real-identity installer is W3-01.`,
    );
  }
  if (same(config.identifier, REAL_IDENTITY.identifier)) {
    throw new Error(
      `identifier "${config.identifier}" is the real SkillPort identity; the real-identity installer is W3-01.`,
    );
  }
  if (!config.productName || !config.identifier || !config.mainBinaryName) {
    throw new Error("config needs productName, identifier and mainBinaryName");
  }
}

/** tauri-bundler `try_add_numeric_build_number`, for `VIProductVersion`. */
export function versionWithBuild(version) {
  const match = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?(?:\+([0-9A-Za-z.-]+))?$/.exec(version);
  if (!match) throw new Error(`invalid app version: ${version}`);
  const [, major, minor, patch, build] = match;
  const numeric = build !== undefined && /^\d+$/.test(build) ? build : "0";
  return `${major}.${minor}.${patch}.${numeric}`;
}

/**
 * The handlebars data tauri-bundler 2.11.0 builds for a current-user,
 * unsigned, single-binary, English-only bundle without WebView2 (GPUI does
 * not use WebView2, so `install_webview2_mode` stays empty and the
 * WebView2 section compiles out).
 */
export function buildTemplateData({
  config,
  version,
  mainBinaryPath,
  licensePath,
  installerIconPath,
  pluginsPath,
  languageFiles,
  estimatedSizeKb,
}) {
  assertSkeletonIdentity(config);
  const data = {
    additional_plugins_paths: [pluginsPath],
    additional_plugins_path: pluginsPath,
    arch: ARCH,
    installer_target: NSIS_TAURI_UTILS.target,
    unicode: true,
    bundle_id: config.identifier,
    manufacturer: config.publisher ?? config.identifier.split(".")[1] ?? config.identifier,
    product_name: config.productName,
    short_description: config.shortDescription ?? "",
    homepage: config.homepage ?? "",
    long_description: config.longDescription ?? "",
    copyright: config.copyright ?? "",
    version,
    version_with_build: versionWithBuild(version),
    allow_downgrades: false,
    compression: config.compression ?? "lzma",
    install_mode: config.installMode ?? "currentUser",
    languages: config.languages ?? ["English"],
    display_language_selector: false,
    language_files: languageFiles,
    main_binary_name: config.mainBinaryName,
    main_binary_path: mainBinaryPath,
    out_file: "nsis-output.exe",
    resources_ancestors: [],
    resources_dirs: [],
    resources: {},
    binaries: {},
    estimated_size: estimatedSizeKb,
    webview2_installer_args: "/silent",
    install_webview2_mode: "",
  };
  if (licensePath) data.license = licensePath;
  if (installerIconPath) data.installer_icon = installerIconPath;
  return data;
}

function hashFile(file, algorithm) {
  return crypto.createHash(algorithm).update(fs.readFileSync(file)).digest("hex").toUpperCase();
}

/** Locate the tauri-cached NSIS toolset and plugin, verifying their hashes. */
export function resolveToolchain(env = process.env) {
  const tauriTools = path.join(env.LOCALAPPDATA ?? "", "tauri");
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

function writeWithBom(file, content) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, Buffer.concat([UTF8_BOM, Buffer.from(content)]));
}

function copyIncludes(fromDir, toDir) {
  for (const entry of fs.readdirSync(fromDir, { withFileTypes: true })) {
    const from = path.join(fromDir, entry.name);
    const to = path.join(toDir, entry.name);
    if (entry.isDirectory()) copyIncludes(from, to);
    else writeWithBom(to, fs.readFileSync(from));
  }
}

function parseArgs(argv) {
  const options = { config: DEFAULT_CONFIG, binary: undefined, version: undefined };
  for (let index = 0; index < argv.length; index += 1) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (flag === "--config") options.config = path.resolve(value);
    else if (flag === "--binary") options.binary = path.resolve(value);
    else if (flag === "--version") options.version = value;
    else throw new Error(`Unknown argument: ${flag}`);
    index += 1;
  }
  return options;
}

/** Stage, render and compile the installer. Returns the installer path. */
export function buildInstaller(options, env = process.env) {
  const config = JSON.parse(fs.readFileSync(options.config, "utf8"));
  assertSkeletonIdentity(config);
  const version =
    options.version ??
    JSON.parse(fs.readFileSync(path.join(REPO_ROOT, "package.json"), "utf8")).version;
  const sourceBinary = options.binary ?? path.join(REPO_ROOT, config.sourceBinary);
  if (!fs.existsSync(sourceBinary)) {
    throw new Error(`${sourceBinary} not found; run cargo build -p skillport-desktop --release first`);
  }
  const toolchain = resolveToolchain(env);

  const releaseDir = path.join(REPO_ROOT, "target", "release");
  const staging = path.join(releaseDir, "nsis-skeleton", ARCH);
  fs.rmSync(staging, { recursive: true, force: true });
  fs.mkdirSync(staging, { recursive: true });

  // The NSIS `File` command installs under the source file name.
  const mainBinaryPath = path.join(staging, `${config.mainBinaryName}.exe`);
  fs.copyFileSync(sourceBinary, mainBinaryPath);

  copyIncludes(path.join(TEMPLATE_DIR, "includes"), staging);
  const languageFiles = (config.languages ?? ["English"]).map((language) => {
    const target = path.join(staging, `${language}.nsh`);
    writeWithBom(target, fs.readFileSync(path.join(TEMPLATE_DIR, "languages", `${language}.nsh`)));
    return target;
  });
  let licensePath;
  if (config.licenseFile) {
    licensePath = path.join(staging, "license_file");
    writeWithBom(licensePath, fs.readFileSync(path.join(REPO_ROOT, config.licenseFile)));
  }

  const data = buildTemplateData({
    config,
    version,
    mainBinaryPath,
    licensePath,
    installerIconPath: config.installerIcon
      ? path.join(REPO_ROOT, config.installerIcon)
      : undefined,
    pluginsPath: toolchain.pluginsPath,
    languageFiles,
    estimatedSizeKb: Math.floor(fs.statSync(mainBinaryPath).size / 1024),
  });
  const template = fs.readFileSync(path.join(TEMPLATE_DIR, "installer.nsi"), "utf8");
  const installerNsi = path.join(staging, "installer.nsi");
  writeWithBom(installerNsi, renderNsisTemplate(template, data));

  const result = spawnSync(
    toolchain.makensis,
    ["-INPUTCHARSET", "UTF8", "-OUTPUTCHARSET", "UTF8", "-V3", installerNsi],
    { cwd: staging, stdio: "inherit" },
  );
  if (result.status !== 0) throw new Error(`makensis failed with exit code ${result.status}`);

  const bundleDir = path.join(releaseDir, "bundle", "nsis-skeleton");
  fs.mkdirSync(bundleDir, { recursive: true });
  const installer = path.join(bundleDir, `${config.productName}_${version}_${ARCH}-setup.exe`);
  fs.renameSync(path.join(staging, data.out_file), installer);
  return installer;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    const installer = buildInstaller(parseArgs(process.argv.slice(2)));
    console.log(`[nsis] ${installer}`);
  } catch (error) {
    console.error(`[nsis] ${error.message}`);
    process.exitCode = 1;
  }
}
