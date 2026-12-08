import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { resolveRepoRoot } from "../lib/repo-root.mjs";

const expectedDefaultRun = "skillport";
const expectedBins = ["skillport", "skillport-cli", "release-signature-verifier"];
const BUNDLE_CLI_FEATURE = "bundle-cli";
// D1: the domain core and the CLI never depend on a UI shell.
const SHELL_FREE_PACKAGES = ["skillport-core", "skillport-cli"];
const FORBIDDEN_PREFIXES = ["tauri", "gpui"];
const DESKTOP_PACKAGE = "skillport-desktop";
const DESKTOP_BIN = "skillport-desktop";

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

export function checkRustEntrypoints({ metadata, tauriConfig }) {
  const issues = [];
  const skillportPackage = metadata.packages.find(({ name }) => name === "skillport");
  if (!skillportPackage) {
    return ["Cargo package 'skillport' was not found."];
  }

  if (skillportPackage.default_run !== expectedDefaultRun) {
    issues.push(
      `Expected default-run '${expectedDefaultRun}', got '${skillportPackage.default_run ?? "unset"}'.`,
    );
  }

  const bins = binTargets(skillportPackage);
  const binaryNames = bins.map(({ name }) => name);
  const missingBins = expectedBins.filter((name) => !binaryNames.includes(name));
  const unexpectedBins = binaryNames.filter((name) => !expectedBins.includes(name));
  if (missingBins.length > 0) {
    issues.push(`Missing binary target(s): ${missingBins.join(", ")}.`);
  }
  if (unexpectedBins.length > 0) {
    issues.push(
      `Unexpected binary target(s) would be included in desktop bundles: ${unexpectedBins.join(", ")}.`,
    );
  }

  // The CLI lives in crates/skillport-cli. Tauri bundles only this package's
  // bins, so a feature-gated shim keeps the CLI in 1.x installers without a
  // second `skillport-cli` output in ordinary workspace builds.
  const cliShim = bins.find(({ name }) => name === "skillport-cli");
  if (cliShim && !(cliShim["required-features"] ?? []).includes(BUNDLE_CLI_FEATURE)) {
    issues.push(`The skillport package's skillport-cli bin must require the ${BUNDLE_CLI_FEATURE} feature.`);
  }
  if (!(tauriConfig.build?.features ?? []).includes(BUNDLE_CLI_FEATURE)) {
    issues.push(
      `tauri.conf.json build.features must include ${BUNDLE_CLI_FEATURE} so installers ship skillport-cli.`,
    );
  }

  const cliPackage = metadata.packages.find(({ name }) => name === "skillport-cli");
  if (!cliPackage || !binTargets(cliPackage).some(({ name }) => name === "skillport-cli")) {
    issues.push("Cargo package 'skillport-cli' must provide the skillport-cli bin.");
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
 * The 2.0 GPUI shell (W0-06). While src-tauri still owns the `skillport` bin,
 * the desktop bin is `skillport-desktop` so the two never overwrite each other
 * in the shared target dir; packaging renames it. W3-08 moves `skillport` over
 * when the Tauri shell is deleted. Every gpui* dependency is pinned exactly
 * (spec D28) because pre-1.0 GPUI breaks between patch releases.
 */
export function checkDesktopPackage(metadata) {
  const desktop = metadata.packages.find(({ name }) => name === DESKTOP_PACKAGE);
  if (!desktop) return [];
  const issues = [];
  const bins = binTargets(desktop).map(({ name }) => name);
  if (bins.length !== 1 || bins[0] !== DESKTOP_BIN) {
    issues.push(
      `Cargo package '${DESKTOP_PACKAGE}' must provide exactly the ${DESKTOP_BIN} bin until W3-08, got: ${bins.join(", ") || "none"}.`,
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
      tauriConfig: JSON.parse(readFileSync(join(repoRoot, "src-tauri", "tauri.conf.json"), "utf8")),
    });
    if (issues.length > 0) {
      for (const issue of issues) console.error(`[entrypointcheck] ${issue}`);
      process.exitCode = 1;
    } else {
      console.log(
        `[entrypointcheck] Passed. default-run=${expectedDefaultRun}; bins=${expectedBins.join(", ")}; `
          + `${SHELL_FREE_PACKAGES.join(", ")} free of ${FORBIDDEN_PREFIXES.map((prefix) => `${prefix}*`).join("/")}; `
          + `${DESKTOP_PACKAGE} bin=${DESKTOP_BIN}, gpui* pinned exactly.`,
      );
    }
  } catch (error) {
    console.error(`[entrypointcheck] ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 1;
  }
}
