#!/usr/bin/env node
// Windows x64 artifacts for the GPUI desktop binary (ticket W3-01, spec §7.1):
// NSIS installer, MSI and portable ZIP, named like the release inventory in
// release-artifacts.mjs. Signing is not done here: the release workflow signs
// the exe and both installers, then the NSIS updater signature and
// latest.json follow (spec §7.2).
//
//   cargo build -p skillport-desktop --release --locked
//   node scripts/release/build-windows-artifacts.mjs [--identity <json>]
//     [--binary <exe>] [--version <semver>] [--out <dir>] [--only nsis,msi,zip]
//
// The default identity is the release one (packaging/windows/skillport.json):
// those installers replace an installed SkillPort 1.x. Use
// packaging/windows/smoke-identity.json for local install runs.
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { buildMsiInstaller } from "./build-msi-installer.mjs";
import { buildNsisInstaller } from "./build-nsis-installer.mjs";
import { writePortableZip } from "./portable-zip.mjs";
import { windowsReleaseAssetNames } from "./release-artifacts.mjs";
import { loadIdentity, REPO_ROOT } from "./windows-identity.mjs";

export const DEFAULT_BINARY = path.join(REPO_ROOT, "target", "release", "skillport-desktop.exe");
export const DEFAULT_OUT_DIR = path.join(REPO_ROOT, "target", "release", "bundle", "windows");
const KINDS = ["nsis", "msi", "zip"];

export function parseArgs(argv) {
  const options = { identity: undefined, binary: DEFAULT_BINARY, version: undefined, out: DEFAULT_OUT_DIR, only: KINDS };
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (value === undefined) throw new Error(`${flag} needs a value`);
    if (flag === "--identity") options.identity = path.resolve(value);
    else if (flag === "--binary") options.binary = path.resolve(value);
    else if (flag === "--version") options.version = value.replace(/^v/, "");
    else if (flag === "--out") options.out = path.resolve(value);
    else if (flag === "--only") {
      options.only = value.split(",").map((kind) => kind.trim());
      const unknown = options.only.filter((kind) => !KINDS.includes(kind));
      if (unknown.length > 0) throw new Error(`Unknown artifact kind(s): ${unknown.join(", ")}`);
    } else throw new Error(`Unknown argument: ${flag}`);
  }
  return options;
}

/** Build the requested artifacts. Returns `{ kind: path }`. */
export function buildWindowsArtifacts(options, env = process.env) {
  const identity = loadIdentity(options.identity);
  const version =
    options.version ?? JSON.parse(fs.readFileSync(path.join(REPO_ROOT, "package.json"), "utf8")).version;
  if (!fs.existsSync(options.binary)) {
    throw new Error(`${options.binary} not found; run cargo build -p skillport-desktop --release first`);
  }
  const names = windowsReleaseAssetNames(version, identity.artifactPrefix);
  const stagingRoot = path.join(REPO_ROOT, "target", "release", "windows-packaging", identity.artifactPrefix);
  const common = { identity, binary: options.binary, version, stagingRoot };
  const built = {};
  if (options.only.includes("nsis")) {
    built.nsis = buildNsisInstaller({ ...common, outputPath: path.join(options.out, names.nsis) }, env);
  }
  if (options.only.includes("msi")) {
    built.msi = buildMsiInstaller({ ...common, outputPath: path.join(options.out, names.msi) }, env);
  }
  if (options.only.includes("zip")) {
    built.zip = writePortableZip({
      binary: options.binary,
      mainBinaryName: identity.mainBinaryName,
      outputPath: path.join(options.out, names.zip),
    });
  }
  return { identity, version, built };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    const { identity, version, built } = buildWindowsArtifacts(parseArgs(process.argv.slice(2)));
    console.log(`[windows] ${identity.kind} identity "${identity.productName}" ${version}`);
    for (const [kind, file] of Object.entries(built)) console.log(`[windows] ${kind}: ${file}`);
  } catch (error) {
    console.error(`[windows] ${error.message}`);
    process.exitCode = 1;
  }
}
