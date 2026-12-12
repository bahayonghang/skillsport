import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { resolveRepoRoot } from "../lib/repo-root.mjs";

const defaultRepoRoot = resolveRepoRoot(import.meta.url);

function readText(rootDir, relativePath) {
  return readFileSync(join(rootDir, ...relativePath.split("/")), "utf8");
}

// The root manifest owns `[workspace.package] version`. Every member listed in
// `[workspace] members` must inherit it, and each member has its own
// `[[package]]` entry in the single workspace Cargo.lock.
export function readWorkspaceMembers(rootDir) {
  const manifest = readText(rootDir, "Cargo.toml");
  const membersBlock = manifest.match(/^\[workspace\][^[]*?^members\s*=\s*\[([^\]]*)\]/m);
  if (!membersBlock) {
    throw new Error("Cargo.toml [workspace] members was not found.");
  }
  const memberPaths = [...membersBlock[1].matchAll(/"([^"]+)"/g)].map((match) => match[1]);
  return memberPaths.map((memberPath) => {
    const manifestPath = `${memberPath}/Cargo.toml`;
    const memberManifest = readText(rootDir, manifestPath);
    const name = memberManifest.match(/^\[package\][^[]*?^name\s*=\s*"([^"]+)"/m)?.[1];
    if (!name) {
      throw new Error(`${manifestPath} [package] name was not found.`);
    }
    if (!/^version\.workspace\s*=\s*true\s*$/m.test(memberManifest)) {
      throw new Error(`${manifestPath} must inherit version.workspace = true.`);
    }
    return { name, manifestPath };
  });
}

function lockPackagePattern(name) {
  return new RegExp(
    `(\\[\\[package\\]\\]\\s*name\\s*=\\s*"${name}"\\s*version\\s*=\\s*")[^"]+(")`,
    "m",
  );
}

function versionTargets(members) {
  const shellTargets = members.some(({ manifestPath }) => manifestPath === "src-tauri/Cargo.toml") ? [
    {
      relativePath: "src-tauri/tauri.conf.json",
      edits: [
        {
          pattern: /("version"\s*:\s*")[^"]+(")/,
          missingMessage: "tauri.conf.json version was not found.",
        },
      ],
    },
  ] : [];
  return [
    ...shellTargets,
    {
      relativePath: "Cargo.toml",
      edits: [
        {
          pattern: /(\[workspace\.package\][^[]*?^version\s*=\s*")[^"]+(")/m,
          missingMessage: "Cargo.toml [workspace.package] version was not found.",
        },
      ],
    },
    {
      relativePath: "Cargo.lock",
      edits: members.map(({ name }) => ({
        pattern: lockPackagePattern(name),
        missingMessage: `Cargo.lock package version for ${name} was not found.`,
      })),
    },
  ];
}

function replaceFirstOrFail(content, pattern, replacement, errorMessage) {
  if (!pattern.test(content)) {
    throw new Error(errorMessage);
  }

  return content.replace(pattern, replacement);
}

function applyEdits(content, edits, version) {
  return edits.reduce(
    (next, edit) => replaceFirstOrFail(next, edit.pattern, `$1${version}$2`, edit.missingMessage),
    content,
  );
}

export function parseSyncVersionArgs(args) {
  if (args.length === 0) {
    return { check: false };
  }

  if (args.length === 1 && args[0] === "--check") {
    return { check: true };
  }

  throw new Error(`Unknown argument: ${args[0] ?? ""}`);
}

export function syncVersion({
  rootDir = defaultRepoRoot,
  check = false,
  log = console.log,
} = {}) {
  const packageJsonPath = join(rootDir, "package.json");
  const packageJson = JSON.parse(readFileSync(packageJsonPath, "utf8"));
  const version = String(packageJson.version ?? "").trim();

  if (!version) {
    throw new Error("package.json is missing a valid version.");
  }

  const targets = versionTargets(readWorkspaceMembers(rootDir));

  const updates = targets.map((target) => {
    const filePath = join(rootDir, ...target.relativePath.split("/"));
    const currentContent = readFileSync(filePath, "utf8");
    const nextContent = applyEdits(currentContent, target.edits, version);
    return { ...target, filePath, currentContent, nextContent };
  });
  const changed = updates.filter((target) => target.currentContent !== target.nextContent);
  const changedFiles = changed.map((target) => target.relativePath);

  if (check && changedFiles.length > 0) {
    throw new Error(
      `[version] metadata is not synced to ${version}: ${changedFiles.join(", ")}. Run just sync-version.`,
    );
  }

  if (!check) {
    for (const target of changed) {
      writeFileSync(target.filePath, target.nextContent);
    }
  }

  if (changedFiles.length === 0) {
    log(`[version] already synced to ${version}`);
  } else {
    log(`[version] synced to ${version}: ${changedFiles.join(", ")}`);
  }

  return { version, changedFiles };
}

function isDirectExecution() {
  return process.argv[1] !== undefined
    && pathToFileURL(resolve(process.argv[1])).href === import.meta.url;
}

if (isDirectExecution()) {
  try {
    syncVersion(parseSyncVersionArgs(process.argv.slice(2)));
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 1;
  }
}
