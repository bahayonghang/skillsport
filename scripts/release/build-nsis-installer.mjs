// NSIS installer for the GPUI desktop binary, built from the vendored
// tauri-bundler 2.11.0 template without the tauri CLI (ticket W3-01).
//
// It mirrors tauri-bundler's `build_nsis_app_installer` (template data keys,
// UTF-8 BOM files, makensis flags) and adds the SkillPort installer hooks
// (packaging/windows/installer-hooks.nsh), which delete the 1.x WebView2
// data directory on install and upgrade (spec §6.3 item 4). Run it through
// scripts/release/build-windows-artifacts.mjs.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { renderNsisTemplate } from "./bundler-template.mjs";
import { PACKAGING_DIR, REPO_ROOT } from "./windows-identity.mjs";
import { NSIS_TAURI_UTILS, resolveNsisToolchain } from "./windows-toolchain.mjs";

export const NSIS_TEMPLATE_DIR = path.join(PACKAGING_DIR, "nsis");
export const NSIS_HOOKS_PATH = path.join(PACKAGING_DIR, "installer-hooks.nsh");

const ARCH = "x64";
const UTF8_BOM = Buffer.from([0xef, 0xbb, 0xbf]);

/** tauri-bundler `try_add_numeric_build_number`, for `VIProductVersion`. */
export function versionWithBuild(version) {
  const match = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?(?:\+([0-9A-Za-z.-]+))?$/.exec(version);
  if (!match) throw new Error(`invalid app version: ${version}`);
  const [, major, minor, patch, build] = match;
  const numeric = build !== undefined && /^\d+$/.test(build) ? build : "0";
  return `${major}.${minor}.${patch}.${numeric}`;
}

/**
 * The handlebars data tauri-bundler 2.11.0 builds for the 1.x bundle config
 * (current-user, unsigned, English, one deep-link scheme). `binaries` maps a
 * staged source path to the installed file name, like tauri's map of the
 * package's other bin targets (1.x shipped `skillport-cli.exe` that way).
 * Deliberate differences: no WebView2 (GPUI does not use it, so
 * `install_webview2_mode` is empty and the section compiles out), the
 * SkillPort `installer_hooks`, and no `release-signature-verifier.exe` (a
 * release tool 1.x shipped only because it was a bin of the same package; the
 * hooks delete the 1.x copy).
 */
export function buildNsisTemplateData({
  identity,
  version,
  mainBinaryPath,
  binaries = {},
  resources = {},
  licensePath,
  installerIconPath,
  installerHooksPath,
  pluginsPath,
  languageFiles,
  estimatedSizeKb,
}) {
  const data = {
    additional_plugins_paths: [pluginsPath],
    additional_plugins_path: pluginsPath,
    arch: ARCH,
    installer_target: NSIS_TAURI_UTILS.target,
    unicode: true,
    bundle_id: identity.identifier,
    manufacturer: identity.publisher,
    product_name: identity.productName,
    short_description: identity.shortDescription ?? "",
    homepage: identity.homepage ?? "",
    long_description: identity.longDescription ?? "",
    copyright: identity.copyright ?? "",
    version,
    version_with_build: versionWithBuild(version),
    allow_downgrades: identity.allowDowngrades ?? false,
    compression: identity.nsis.compression ?? "lzma",
    install_mode: identity.nsis.installMode,
    languages: identity.nsis.languages ?? ["English"],
    display_language_selector: false,
    language_files: languageFiles,
    main_binary_name: identity.mainBinaryName,
    main_binary_path: mainBinaryPath,
    out_file: "nsis-output.exe",
    resources_ancestors: [],
    resources_dirs: [],
    resources,
    binaries,
    estimated_size: estimatedSizeKb,
    deep_link_protocols: identity.deepLinkSchemes,
    installer_hooks: installerHooksPath,
    webview2_installer_args: "/silent",
    install_webview2_mode: "",
  };
  if (licensePath) data.license = licensePath;
  if (installerIconPath) data.installer_icon = installerIconPath;
  return data;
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

/**
 * Stage, render and compile the installer for `identity`.
 * Writes `outputPath` and returns it.
 */
export function buildNsisInstaller(
  { identity, binary, extraBinaries = [], extraResources = [], version, stagingRoot, outputPath },
  env = process.env,
) {
  const toolchain = resolveNsisToolchain(env);
  const staging = path.join(stagingRoot, "nsis", ARCH);
  fs.rmSync(staging, { recursive: true, force: true });
  fs.mkdirSync(staging, { recursive: true });

  // The NSIS `File` command installs under the source file name.
  const mainBinaryPath = path.join(staging, `${identity.mainBinaryName}.exe`);
  fs.copyFileSync(binary, mainBinaryPath);
  const binaries = {};
  for (const extra of extraBinaries) {
    const staged = path.join(staging, `${extra.name}.exe`);
    fs.copyFileSync(extra.path, staged);
    binaries[staged] = `${extra.name}.exe`;
  }
  const resources = {};
  for (const resource of extraResources) {
    const targetName = resource.name ?? path.basename(resource.path);
    const staged = path.join(staging, targetName);
    fs.copyFileSync(resource.path, staged);
    resources[staged] = [targetName, targetName];
  }

  copyIncludes(path.join(NSIS_TEMPLATE_DIR, "includes"), staging);
  const languageFiles = (identity.nsis.languages ?? ["English"]).map((language) => {
    const target = path.join(staging, `${language}.nsh`);
    writeWithBom(target, fs.readFileSync(path.join(NSIS_TEMPLATE_DIR, "languages", `${language}.nsh`)));
    return target;
  });
  let licensePath;
  if (identity.licenseFile) {
    licensePath = path.join(staging, "license_file");
    writeWithBom(licensePath, fs.readFileSync(path.join(REPO_ROOT, identity.licenseFile)));
  }

  const data = buildNsisTemplateData({
    identity,
    version,
    mainBinaryPath,
    binaries,
    resources,
    licensePath,
    installerIconPath: path.join(REPO_ROOT, identity.icon),
    installerHooksPath: NSIS_HOOKS_PATH,
    pluginsPath: toolchain.pluginsPath,
    languageFiles,
    // tauri-bundler `generate_estimated_size`: main binary plus binaries.
    estimatedSizeKb: Math.floor(
      [mainBinaryPath, ...Object.keys(binaries)].reduce((sum, file) => sum + fs.statSync(file).size, 0) / 1024,
    ),
  });
  const template = fs.readFileSync(path.join(NSIS_TEMPLATE_DIR, "installer.nsi"), "utf8");
  const installerNsi = path.join(staging, "installer.nsi");
  // Standard PE version resource, readable without running the installer.
  const stamp = `VIAddVersionKey "Comments" "SkillPort:${identity.identitySha256}"`;
  writeWithBom(installerNsi, `${renderNsisTemplate(template, data)}\n${stamp}\n`);

  const result = spawnSync(
    toolchain.makensis,
    ["-INPUTCHARSET", "UTF8", "-OUTPUTCHARSET", "UTF8", "-V3", installerNsi],
    { cwd: staging, stdio: "inherit" },
  );
  if (result.status !== 0) throw new Error(`makensis failed with exit code ${result.status}`);

  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.rmSync(outputPath, { force: true });
  fs.renameSync(path.join(staging, data.out_file), outputPath);
  return outputPath;
}
