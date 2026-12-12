#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const SEMVER_TAG = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
const COMMIT_SHA = /^[0-9a-f]{40}$/i;
export const RESOLVER_SUBPROCESS_TIMEOUT_MS = 120_000;
export const RESOLVER_OUTPUT_CAP_BYTES = 1_048_576;

export function parseReleaseTag(tag) {
  const normalized = String(tag ?? "").trim();
  const match = SEMVER_TAG.exec(normalized);
  if (!match) {
    throw new Error(`Release tag must match v<semver>: ${normalized || "<missing>"}.`);
  }
  return { tag: normalized, version: normalized.slice(1) };
}

export function validateVersionSet({ tag, packageVersion, tauriVersion, cargoVersion, hasTauriShell = true }) {
  const context = parseReleaseTag(tag);
  for (const [label, actual] of [
    ["package.json", packageVersion],
    ...(hasTauriShell ? [["src-tauri/tauri.conf.json", tauriVersion]] : []),
    ["Cargo workspace (Cargo.toml/Cargo.lock)", cargoVersion],
  ]) {
    if (actual !== context.version) {
      throw new Error(`${label} version mismatch: expected ${context.version}, got ${actual ?? "<missing>"}.`);
    }
  }
  return context;
}

// SkillPort 2.x ships from the GPUI desktop crate (docs/specs/2.0-gpui/spec.md).
// The GPUI packagers can rehearse before the cutover. Only W3-08 may lift
// the publication block while the 1.x shell is still in the workspace.
export function assertReleasableShell({ version, hasTauriShell }) {
  const major = Number.parseInt(String(version ?? "").split(".")[0], 10);
  if (hasTauriShell && Number.isInteger(major) && major >= 2) {
    throw new Error(
      `SkillPort ${version} must ship from the GPUI desktop crate; the Tauri shell (src-tauri/tauri.conf.json) may only publish 1.x releases. See docs/specs/2.0-gpui/spec.md.`,
    );
  }
}

function isTimeoutError(error) {
  if (!error || typeof error !== "object") {
    return false;
  }
  return error.code === "ETIMEDOUT" || error.error?.code === "ETIMEDOUT";
}

function isMaxBufferError(error) {
  if (!error || typeof error !== "object") {
    return false;
  }
  const code = error.code ?? error.error?.code;
  return code === "ERR_CHILD_PROCESS_STDIO_MAXBUFFER" || code === "ENOBUFS";
}

export function run(command, args, cwd, options = {}) {
  const timeoutMs = options.timeoutMs ?? RESOLVER_SUBPROCESS_TIMEOUT_MS;
  const maxBuffer = options.maxBuffer ?? RESOLVER_OUTPUT_CAP_BYTES;
  try {
    return execFileSync(command, args, {
      cwd,
      encoding: "utf8",
      windowsHide: true,
      timeout: timeoutMs,
      maxBuffer,
    }).trim();
  } catch (error) {
    if (isTimeoutError(error)) {
      throw new Error(`release-context: ${command} timed out after ${timeoutMs}ms.`);
    }
    if (isMaxBufferError(error)) {
      throw new Error(`release-context: ${command} output exceeded ${maxBuffer} bytes.`);
    }
    throw error;
  }
}

export function resolveReleaseTag({ tag, cwd = process.cwd(), exec = run }) {
  const parsedTag = parseReleaseTag(tag);
  const sha = exec("git", ["rev-parse", `${parsedTag.tag}^{commit}`], cwd);
  exec("git", ["merge-base", "--is-ancestor", sha, "origin/main"], cwd);
  return { ...parsedTag, sha };
}

export function resolveRehearsalRef({ sha, cwd = process.cwd(), exec = run }) {
  const normalized = String(sha ?? "").trim();
  if (!COMMIT_SHA.test(normalized)) {
    throw new Error("Rehearsal ref must be an exact 40-character commit SHA.");
  }
  const resolved = exec("git", ["rev-parse", `${normalized}^{commit}`], cwd);
  if (resolved.toLowerCase() !== normalized.toLowerCase()) {
    throw new Error("Rehearsal ref did not resolve to the requested commit SHA.");
  }
  exec("git", ["merge-base", "--is-ancestor", resolved, "origin/main"], cwd);
  return { sha: resolved };
}

// Every workspace member inherits `[workspace.package] version`; the release
// version is the shared value, and members that disagree are a release blocker.
export function cargoWorkspaceVersion(metadata) {
  const members = new Set(metadata.workspace_members ?? []);
  const packages = (metadata.packages ?? []).filter((candidate) => members.has(candidate.id));
  const required = Number.parseInt(packages[0]?.version, 10) >= 2
    ? ["skillport-desktop", "skillport-cli"]
    : ["skillport"];
  for (const name of required) {
    if (!packages.some((candidate) => candidate.name === name)) {
      throw new Error(`Cargo metadata does not contain the ${name} package.`);
    }
  }
  const versions = new Set(packages.map((candidate) => candidate.version));
  if (versions.size !== 1) {
    const listed = packages.map((candidate) => `${candidate.name}@${candidate.version}`).join(", ");
    throw new Error(`Cargo workspace members disagree on version: ${listed}.`);
  }
  return packages[0].version;
}

export function readCargoWorkspaceVersion({ cwd, exec }) {
  const metadata = JSON.parse(
    exec(
      "cargo",
      ["metadata", "--manifest-path", "Cargo.toml", "--locked", "--no-deps", "--format-version", "1"],
      cwd,
    ),
  );
  return cargoWorkspaceVersion(metadata);
}

function validateCheckout({ tag, cwd, exec }) {
  const packageJson = JSON.parse(fs.readFileSync(path.join(cwd, "package.json"), "utf8"));
  const cargoVersion = readCargoWorkspaceVersion({ cwd, exec });
  const config = path.join(cwd, "src-tauri", "tauri.conf.json");
  const hasTauriShell = fs.existsSync(config) || fs.existsSync(path.join(cwd, "src-tauri", "Cargo.toml"));
  const context = validateVersionSet({
    tag: tag ?? `v${cargoVersion}`,
    packageVersion: packageJson.version,
    hasTauriShell,
    tauriVersion: hasTauriShell ? JSON.parse(fs.readFileSync(config, "utf8")).version : undefined,
    cargoVersion,
  });
  return { context: { ...context, releaseName: `SkillPort v${context.version}` }, hasTauriShell };
}

export function resolveReleaseContext({ tag, cwd = process.cwd(), exec = run }) {
  const release = resolveReleaseTag({ tag, cwd, exec });
  const { context, hasTauriShell } = validateCheckout({ tag: release.tag, cwd, exec });
  assertReleasableShell({ version: context.version, hasTauriShell });
  return { ...context, sha: release.sha };
}

export function resolveRehearsalContext({ sha, cwd = process.cwd(), exec = run }) {
  const rehearsal = resolveRehearsalRef({ sha, cwd, exec });
  const { context } = validateCheckout({ cwd, exec });
  return { ...context, sha: rehearsal.sha };
}

export function writeGitHubOutputs(context, outputPath) {
  const lines = [
    `tag=${context.tag}`,
    `version=${context.version}`,
    `sha=${context.sha}`,
    `release_name=${context.releaseName}`,
    `mode=${context.mode}`,
  ];
  fs.appendFileSync(outputPath, `${lines.join("\n")}\n`);
}

const entryPath = process.argv[1] ? path.resolve(process.argv[1]) : "";
if (entryPath && import.meta.url === pathToFileURL(entryPath).href) {
  const tagIndex = process.argv.indexOf("--tag");
  const tag = tagIndex >= 0 ? process.argv[tagIndex + 1] : process.env.RELEASE_TAG;
  const shaIndex = process.argv.indexOf("--sha");
  const sha = shaIndex >= 0 ? process.argv[shaIndex + 1] : process.env.REHEARSAL_REF;
  const modeIndex = process.argv.indexOf("--mode");
  const mode = modeIndex >= 0 ? process.argv[modeIndex + 1] : process.env.RELEASE_MODE || "publish";
  if (!new Set(["rehearsal", "publish"]).has(mode)) throw new Error("Release mode must be rehearsal or publish.");
  if (process.argv.includes("--resolve-only")) {
    console.log(mode === "rehearsal" ? resolveRehearsalRef({ sha }).sha : resolveReleaseTag({ tag }).sha);
    process.exit(0);
  }
  const context = mode === "rehearsal" ? resolveRehearsalContext({ sha }) : resolveReleaseContext({ tag });
  context.mode = mode;
  if (process.env.GITHUB_OUTPUT) {
    writeGitHubOutputs(context, process.env.GITHUB_OUTPUT);
  }
  console.log(`Release context frozen: ${context.tag} -> ${context.sha}.`);
}
