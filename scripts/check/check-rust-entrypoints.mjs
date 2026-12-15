import { spawnSync } from "node:child_process";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { resolveRepoRoot } from "../lib/repo-root.mjs";

// D1: the domain core and the CLI never depend on a UI shell.
const SHELL_FREE_PACKAGES = ["skillport-core", "skillport-cli"];
const FORBIDDEN_PREFIXES = ["tauri", "gpui"];
const DESKTOP_PACKAGE = "skillport-desktop";
const DESKTOP_BIN = "skillport";
const CLI_PACKAGE = "skillport-cli";
const CLI_BIN = "skillport-cli";
const VERIFIER_PACKAGE = "skillport-release-verifier";
const VERIFIER_BIN = "skillport-release-verifier";

/** Every forbidden package reachable from `rootNames`, as `root -> package`. */
export function findForbiddenDependencies(metadata, rootNames, forbiddenPrefixes) {
  const byId = new Map(metadata.packages.map((entry) => [entry.id, entry]));
  const nodes = new Map((metadata.resolve?.nodes ?? []).map((entry) => [entry.id, entry]));
  const hits = [];
  for (const rootName of rootNames) {
    const root = metadata.packages.find((entry) => entry.name === rootName);
    if (!root) continue;
    const seen = new Set([root.id]);
    const queue = [root.id];
    const forbidden = new Set();
    while (queue.length > 0) {
      const current = nodes.get(queue.shift());
      for (const dep of current?.deps ?? []) {
        if (seen.has(dep.pkg)) continue;
        seen.add(dep.pkg);
        queue.push(dep.pkg);
        const name = byId.get(dep.pkg)?.name ?? dep.pkg;
        if (forbiddenPrefixes.some((prefix) => name.startsWith(prefix))) {
          forbidden.add(name);
        }
      }
    }
    hits.push(...[...forbidden].sort().map((name) => `${rootName} -> ${name}`));
  }
  return hits;
}

function binTargets(cargoPackage) {
  return cargoPackage.targets.filter(({ kind }) => kind.includes("bin"));
}

export function checkRustEntrypoints({ metadata }) {
  const issues = [];

  const cliPackage = metadata.packages.find(({ name }) => name === CLI_PACKAGE);
  const cliBins = cliPackage ? binTargets(cliPackage).map(({ name }) => name) : [];
  if (!cliPackage || cliBins.length !== 1 || cliBins[0] !== CLI_BIN) {
    issues.push(`Cargo package '${CLI_PACKAGE}' must provide the ${CLI_BIN} bin.`);
  }

  const verifierPackage = metadata.packages.find(({ name }) => name === VERIFIER_PACKAGE);
  const verifierBins = verifierPackage ? binTargets(verifierPackage).map(({ name }) => name) : [];
  if (!verifierPackage || verifierBins.length !== 1 || verifierBins[0] !== VERIFIER_BIN) {
    issues.push(`Cargo package '${VERIFIER_PACKAGE}' must provide the ${VERIFIER_BIN} bin.`);
  }

  const forbidden = findForbiddenDependencies(metadata, SHELL_FREE_PACKAGES, FORBIDDEN_PREFIXES);
  if (forbidden.length > 0) {
    issues.push(
      `skillport-core and skillport-cli must not depend on tauri*/gpui* crates: ${forbidden.join(", ")}.`,
    );
  }
  issues.push(...checkDesktopPackage(metadata));
  return issues;
}

/**
 * The 2.0 GPUI shell owns the `skillport` binary. Every gpui* dependency is
 * pinned exactly (spec D27) because pre-1.0 GPUI breaks between patch releases.
 */
export function checkDesktopPackage(metadata) {
  const desktop = metadata.packages.find(({ name }) => name === DESKTOP_PACKAGE);
  if (!desktop) {
    return [`Cargo package '${DESKTOP_PACKAGE}' was not found.`];
  }
  const issues = [];
  const bins = binTargets(desktop).map(({ name }) => name);
  if (bins.length !== 1 || bins[0] !== DESKTOP_BIN) {
    issues.push(
      `Cargo package '${DESKTOP_PACKAGE}' must provide exactly the ${DESKTOP_BIN} bin, got: ${bins.join(", ") || "none"}.`,
    );
  }
  const loosePins = (desktop.dependencies ?? [])
    .filter(({ name, req }) => name.startsWith("gpui") && !String(req).startsWith("="))
    .map(({ name, req }) => `${name} ${req}`);
  if (loosePins.length > 0) {
    issues.push(`gpui* dependencies of ${DESKTOP_PACKAGE} must be exact (=x.y.z) pins: ${loosePins.join(", ")}.`);
  }
  return issues;
}

function readCargoMetadata(repoRoot) {
  const result = spawnSync(
    "cargo",
    ["metadata", "--manifest-path", join(repoRoot, "Cargo.toml"), "--locked", "--format-version", "1"],
    { cwd: repoRoot, encoding: "utf8", windowsHide: true, maxBuffer: 64 * 1024 * 1024 },
  );
  if (result.error) {
    throw new Error(`Failed to start cargo: ${result.error.message}`);
  }
  if (result.status !== 0) {
    process.stderr.write(result.stderr);
    throw new Error(`cargo metadata failed with exit code ${result.status ?? 1}.`);
  }
  try {
    return JSON.parse(result.stdout);
  } catch (error) {
    throw new Error(`Invalid cargo metadata JSON: ${error.message}`);
  }
}

function isDirectExecution() {
  return process.argv[1] !== undefined
    && pathToFileURL(resolve(process.argv[1])).href === import.meta.url;
}

if (isDirectExecution()) {
  try {
    const repoRoot = resolveRepoRoot(import.meta.url);
    const issues = checkRustEntrypoints({
      metadata: readCargoMetadata(repoRoot),
    });
    if (issues.length > 0) {
      for (const issue of issues) console.error(`[entrypointcheck] ${issue}`);
      process.exitCode = 1;
    } else {
      console.log(
        `[entrypointcheck] Passed. bins=${DESKTOP_BIN}, ${CLI_BIN}, ${VERIFIER_BIN}; `
          + `${SHELL_FREE_PACKAGES.join(", ")} free of ${FORBIDDEN_PREFIXES.map((prefix) => `${prefix}*`).join("/")}; `
          + `${DESKTOP_PACKAGE} gpui* pinned exactly.`,
      );
    }
  } catch (error) {
    console.error(`[entrypointcheck] ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 1;
  }
}
