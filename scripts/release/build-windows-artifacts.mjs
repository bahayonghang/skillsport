#!/usr/bin/env node
// Windows x64 artifacts for the GPUI desktop binary (ticket W3-01, spec §7.1):
// NSIS installer, MSI and portable ZIP, named like the release inventory in
// release-artifacts.mjs. Signing is not done here: the release workflow signs
// the exe and both installers, then the NSIS updater signature and
// latest.json follow (spec §7.2).
//
//   cargo build -p skillport-desktop --release --locked
//   cargo build -p skillport-cli --release --locked
//   node scripts/release/build-windows-artifacts.mjs [--identity <json>]
//     [--binary <exe>] [--cli-binary <exe>] [--version <semver>] [--out <dir>]
//     [--only nsis,msi,zip]
//
// The installers put skillport-cli.exe next to skillport.exe, as the 1.x
// installers did; the ZIP holds skillport.exe only, like the 1.x ZIP.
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

export const DEFAULT_BINARY = path.join(REPO_ROOT, "target", "release", "skillport.exe");
export const DEFAULT_CLI_BINARY = path.join(REPO_ROOT, "target", "release", "skillport-cli.exe");
export const DEFAULT_NOTICES_PATH = path.join(REPO_ROOT, "THIRD-PARTY-NOTICES.txt");
export const DEFAULT_OUT_DIR = path.join(REPO_ROOT, "target", "release", "bundle", "windows");
const KINDS = ["nsis", "msi", "zip"];

export function parseArgs(argv) {
  const options = {
    identity: undefined,
    binary: DEFAULT_BINARY,
    cliBinary: DEFAULT_CLI_BINARY,
    version: undefined,
    out: DEFAULT_OUT_DIR,
    only: KINDS,
  };
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (value === undefined) throw new Error(`${flag} needs a value`);
    if (flag === "--identity") options.identity = path.resolve(value);
    else if (flag === "--binary") options.binary = path.resolve(value);
    else if (flag === "--cli-binary") options.cliBinary = path.resolve(value);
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
  const installers = options.only.filter((kind) => kind !== "zip");
  if (installers.length > 0 && !fs.existsSync(options.cliBinary)) {
    throw new Error(`${options.cliBinary} not found; run cargo build -p skillport-cli --release first`);
  }
  if (!fs.existsSync(DEFAULT_NOTICES_PATH)) {
    throw new Error(`${DEFAULT_NOTICES_PATH} not found; THIRD-PARTY-NOTICES.txt is required for distribution.`);
  }
  const names = windowsReleaseAssetNames(version, identity.artifactPrefix);
  const stagingRoot = path.join(REPO_ROOT, "target", "release", "windows-packaging", identity.artifactPrefix);
  const common = {
    identity,
    binary: options.binary,
    extraBinaries: [{ name: "skillport-cli", path: options.cliBinary }],
    extraResources: [{ name: "THIRD-PARTY-NOTICES.txt", path: DEFAULT_NOTICES_PATH }],
    version,
    stagingRoot,
  };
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
      noticesPath: DEFAULT_NOTICES_PATH,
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
