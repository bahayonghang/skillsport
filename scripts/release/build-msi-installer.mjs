// MSI for the GPUI desktop binary, built from the vendored tauri-bundler
// 2.11.0 WiX template without the tauri CLI (ticket W3-01).
//
// It mirrors tauri-bundler's `build_wix_app_installer` for the 1.x config
// (template data, RTF license, locale file, candle / light arguments and
// environment), so the MSI keeps the 1.x upgrade code, product name, install
// directory and `Path` component GUID and replaces a 1.x MSI through its
// MajorUpgrade. Deliberate differences: no WebView2 bootstrapper, the legacy
// WebView2 data cleanup fragment (spec §6.3 item 4), stable GUIDs for the
// extra binary components (tauri draws random ones per build), and no
// `release-signature-verifier.exe` (the MajorUpgrade removes the 1.x copy
// with the rest of the old product). Run it through
// scripts/release/build-windows-artifacts.mjs.
import crypto from "node:crypto";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { renderWixTemplate } from "./bundler-template.mjs";
import { PACKAGING_DIR, REPO_ROOT } from "./windows-identity.mjs";
import { resolveWixToolset } from "./windows-toolchain.mjs";

export const WIX_TEMPLATE_DIR = path.join(PACKAGING_DIR, "wix");
export const CLEANUP_FRAGMENT_PATH = path.join(PACKAGING_DIR, "wix-fragments", "legacy-webview-cleanup.wxs");
export const CLEANUP_COMPONENT_ID = "SkillPortLegacyWebView2DataCleanup";

const ARCH = "x64";

/** tauri-bundler's `UUID_NAMESPACE` for identifier-derived v5 GUIDs. */
export const TAURI_UUID_NAMESPACE = Uint8Array.from([
  0xfd, 0x85, 0x95, 0xa8, 0x17, 0xa3, 0x47, 0x4e, 0xa6, 0x16, 0x76, 0x14, 0x8d, 0xfa, 0x0c, 0x7b,
]);

/** RFC 4122 version 5 UUID (SHA-1 of namespace bytes + name). */
export function uuidV5(namespace, name) {
  const hash = crypto.createHash("sha1").update(namespace).update(Buffer.from(name, "utf8")).digest();
  const bytes = hash.subarray(0, 16);
  bytes[6] = (bytes[6] & 0x0f) | 0x50;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = bytes.toString("hex");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** tauri-bundler `convert_version` + `validate_wix_version`. */
export function wixVersion(version) {
  const match = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+([0-9A-Za-z.-]+))?$/.exec(version);
  if (!match) throw new Error(`invalid app version: ${version}`);
  const [, major, minor, patch, pre, build] = match;
  const numericExtra = (value, label) => {
    if (!/^\d+$/.test(value) || Number(value) > 65535) {
      throw new Error(`optional ${label} in app version must be numeric-only and cannot be greater than 65535 for msi target`);
    }
    return value;
  };
  let converted = version;
  if (build !== undefined) converted = `${major}.${minor}.${patch}.${numericExtra(build, "build metadata")}`;
  else if (pre !== undefined) converted = `${major}.${minor}.${patch}.${numericExtra(pre, "pre-release identifier")}`;
  if (Number(major) > 255) throw new Error("app version major number cannot be greater than 255");
  if (Number(minor) > 255) throw new Error("app version minor number cannot be greater than 255");
  if (Number(patch) > 65535) throw new Error("app version patch number cannot be greater than 65535");
  return converted;
}

/** tauri-bundler's RTF wrapper for a plain-text license file. */
export function licenseRtf(text) {
  return (
    "{\\rtf1\\ansi\\ansicpg1252\\deff0\\nouicompat\\deflang1033{\\fonttbl{\\f0\\fnil\\fcharset0 Calibri;}}\n" +
    "{\\*\\generator Riched20 10.0.18362}\\viewkind4\\uc1\n" +
    `\\pard\\sa200\\sl276\\slmult1\\f0\\fs22\\lang9 ${text.replaceAll("\n", "\\par ")}\\par\n}\n`
  );
}

/** tauri-bundler's default `locale.wxl` for a language without a custom file. */
export function localeWxl(language, productName) {
  const languages = JSON.parse(fs.readFileSync(path.join(WIX_TEMPLATE_DIR, "languages.json"), "utf8"));
  const metadata = languages[language];
  if (!metadata) throw new Error(`Language ${language} not found`);
  const localeContents = `<WixLocalization Culture="${language.toLowerCase()}" xmlns="http://schemas.microsoft.com/wix/2006/localization"></WixLocalization>`;
  const strings = fs
    .readFileSync(path.join(WIX_TEMPLATE_DIR, "default-locale-strings.xml"), "utf8")
    .replaceAll("__language__", String(metadata.langId))
    .replaceAll("__codepage__", String(metadata.asciiCode))
    .replaceAll("__productName__", productName);
  let unset = "";
  for (const line of strings.split("\n").filter((value) => value !== "")) {
    const id = line.slice("<String ".length, line.indexOf(">"));
    if (!localeContents.includes(id)) unset += line;
  }
  return localeContents.replace("</WixLocalization>", `${unset}</WixLocalization>`);
}

/** tauri-bundler `wix_identifier`: a WiX id from a bin name. */
export function wixIdentifier(name) {
  let id = name.replaceAll("-", "_").replace(/[^A-Za-z0-9_.]/g, "");
  if (!/^[A-Za-z_]/.test(id)) id = `_${id}`;
  return id;
}

/**
 * tauri-bundler's entry for a non-main bin target. The component GUID is
 * derived from the identifier and the bin name rather than random, so it stays
 * the same across builds and versions.
 */
export function wixBinary(identity, name, binaryPath) {
  return {
    guid: uuidV5(TAURI_UUID_NAMESPACE, `${identity.identifier}.bin.${name}`),
    path: binaryPath,
    id: wixIdentifier(name),
  };
}

/**
 * Deterministic WiX component metadata for a static root-level resource such
 * as `THIRD-PARTY-NOTICES.txt`.
 */
export function wixResource(identity, name, resourcePath) {
  const sanitized = name.replace(/[^A-Za-z0-9_]/g, "_");
  const id = `Res_${sanitized}`;
  const guid = uuidV5(TAURI_UUID_NAMESPACE, `${identity.identifier}.resource.${name}`);
  return {
    guid,
    path: resourcePath,
    id,
    xml:
      `<Component Id="${id}" Guid="${guid}" Win64="$(var.Win64)">\n` +
      `                <File Id="File_${id}" Source="${resourcePath}" KeyPath="yes"/>\n` +
      `            </Component>`,
  };
}

/**
 * The handlebars data tauri-bundler 2.11.0 builds for the 1.x WiX config
 * (`wix.language`, `wix.upgradeCode`, no fragments, no elevated update task),
 * without WebView2 and with `componentRefs` naming the cleanup component.
 */
export function buildWixTemplateData({
  identity,
  version,
  mainBinaryPath,
  binaries = [],
  resources = [],
  iconPath,
  licenseRtfPath,
  componentRefs,
}) {
  const pathGuid = uuidV5(TAURI_UUID_NAMESPACE, identity.identifier);
  const data = {
    install_webview: false,
    webview_installer_args: "/silent",
    product_name: identity.productName,
    version: wixVersion(version),
    long_description: identity.longDescription ?? "",
    homepage: identity.homepage,
    bundle_id: identity.identifier,
    manufacturer: identity.publisher,
    upgrade_code: identity.wix.upgradeCode,
    allow_downgrades: identity.allowDowngrades ?? false,
    path_component_guid: pathGuid,
    shortcut_guid: pathGuid,
    binaries,
    resources: resources.map((resource) => resource.xml).join("\n            "),
    resource_file_ids: resources.map((resource) => resource.id),
    merge_modules: [],
    main_binary_name: identity.mainBinaryName,
    main_binary_path: mainBinaryPath,
    icon_path: iconPath,
    component_group_refs: [],
    component_refs: componentRefs,
    feature_group_refs: [],
    feature_refs: [],
    merge_refs: [],
    deep_link_protocols: identity.deepLinkSchemes,
  };
  if (licenseRtfPath) data.license = licenseRtfPath;
  return data;
}

export function renderCleanupFragment(identity) {
  return renderWixTemplate(fs.readFileSync(CLEANUP_FRAGMENT_PATH, "utf8"), {
    bundle_id: identity.identifier,
    manufacturer: identity.publisher,
    product_name: identity.productName,
    component_id: CLEANUP_COMPONENT_ID,
    identity_hash: identity.identitySha256,
  });
}

/** WiX extensions a source needs, found the way tauri-bundler finds them. */
export function candleExtensions(source) {
  return [...source.matchAll(/"http:\/\/schemas\.microsoft\.com\/wix\/(\w+)"/g)].map(
    (match) => `Wix${match[1]}.dll`,
  );
}

/** tauri-bundler `clear_env_for_wix`: only SYSTEMROOT, TMP, TEMP and TAURI*. */
function wixEnv(env) {
  const kept = {};
  for (const [key, value] of Object.entries(env)) {
    const upper = key.toUpperCase();
    if (["SYSTEMROOT", "TMP", "TEMP"].includes(upper) || upper.startsWith("TAURI")) kept[upper] = value;
  }
  return kept;
}

function run(tool, args, cwd, env) {
  const result = spawnSync(tool, args, { cwd, env: wixEnv(env), stdio: "inherit" });
  if (result.status !== 0) {
    throw new Error(`${path.basename(tool)} failed with exit code ${result.status ?? result.error?.message}`);
  }
}

/** Stage, render, compile and link the MSI for `identity`. Returns `outputPath`. */
export function buildMsiInstaller(
  { identity, binary, extraBinaries = [], extraResources = [], version, stagingRoot, outputPath },
  env = process.env,
) {
  const wix = resolveWixToolset(env);
  const staging = path.join(stagingRoot, "wix", ARCH);
  fs.rmSync(staging, { recursive: true, force: true });
  fs.mkdirSync(staging, { recursive: true });

  // tauri-bundler links the binary from the target dir under its bin name;
  // the File element installs it under its source name.
  const mainBinaryPath = path.join(staging, "bin", `${identity.mainBinaryName}.exe`);
  fs.mkdirSync(path.dirname(mainBinaryPath), { recursive: true });
  fs.copyFileSync(binary, mainBinaryPath);
  const binaries = extraBinaries.map((extra) => {
    const staged = path.join(staging, "bin", `${extra.name}.exe`);
    fs.copyFileSync(extra.path, staged);
    return wixBinary(identity, extra.name, staged);
  });
  const resources = extraResources.map((resource) => {
    const targetName = resource.name ?? path.basename(resource.path);
    const staged = path.join(staging, targetName);
    fs.copyFileSync(resource.path, staged);
    return wixResource(identity, targetName, staged);
  });
  const iconPath = path.join(staging, "icon.ico");
  fs.copyFileSync(path.join(REPO_ROOT, identity.icon), iconPath);
  let licenseRtfPath;
  if (identity.licenseFile) {
    licenseRtfPath = path.join(staging, "LICENSE.rtf");
    fs.writeFileSync(licenseRtfPath, licenseRtf(fs.readFileSync(path.join(REPO_ROOT, identity.licenseFile), "utf8")));
  }

  const data = buildWixTemplateData({
    identity,
    version,
    mainBinaryPath,
    binaries,
    resources,
    iconPath,
    licenseRtfPath,
    componentRefs: [CLEANUP_COMPONENT_ID],
  });
  const sources = [
    ["main.wxs", renderWixTemplate(fs.readFileSync(path.join(WIX_TEMPLATE_DIR, "main.wxs"), "utf8"), data)],
    ["legacy-webview-cleanup.wxs", renderCleanupFragment(identity)],
  ];
  const linkExtensions = new Set(["WixUIExtension.dll", "WixUtilExtension.dll"]);
  for (const [name, source] of sources) {
    const file = path.join(staging, name);
    fs.writeFileSync(file, source);
    const extensions = candleExtensions(source);
    extensions.forEach((extension) => linkExtensions.add(extension));
    run(
      wix.candle,
      [
        ...extensions.flatMap((extension) => ["-ext", path.join(wix.dir, extension)]),
        "-arch",
        ARCH,
        file,
        `-dSourceDir=${mainBinaryPath}`,
      ],
      staging,
      env,
    );
  }

  const localePath = path.join(staging, "locale.wxl");
  fs.writeFileSync(localePath, localeWxl(identity.wix.language, identity.productName));
  const msiOutput = path.join(staging, "output.msi");
  run(
    wix.light,
    [
      ...[...linkExtensions].flatMap((extension) => ["-ext", path.join(wix.dir, extension)]),
      "-o",
      msiOutput,
      `-cultures:${identity.wix.language.toLowerCase()}`,
      "-loc",
      localePath,
      "*.wixobj",
    ],
    staging,
    env,
  );
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.rmSync(outputPath, { force: true });
  fs.renameSync(msiOutput, outputPath);
  return outputPath;
}
