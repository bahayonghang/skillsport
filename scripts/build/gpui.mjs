import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
} from "node:fs";
import { basename, join, relative, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { resolveRepoRoot } from "../lib/repo-root.mjs";
import {
  buildWindowsArtifacts,
  DEFAULT_BINARY,
  DEFAULT_CLI_BINARY,
  DEFAULT_OUT_DIR,
} from "../release/build-windows-artifacts.mjs";
import {
  buildUnixArtifacts,
  planUnixPackaging,
} from "../release/build-unix-artifacts.mjs";
import { windowsReleaseAssetNames } from "../release/release-artifacts.mjs";
import {
  loadIdentity,
  RELEASE_IDENTITY_PATH,
  SMOKE_IDENTITY_PATH,
} from "../release/windows-identity.mjs";

const defaultRepoRoot = resolveRepoRoot(import.meta.url);

export const WINDOWS_KINDS = Object.freeze(["nsis", "msi", "zip"]);
export const DEFAULT_WINDOWS_ONLY = Object.freeze(["nsis"]);

const LINUX_ARCH_MAP = Object.freeze({
  x64: "x86_64",
  arm64: "arm64",
});

const MACOS_TARGETS = Object.freeze([
  "aarch64-apple-darwin",
  "x86_64-apple-darwin",
]);

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function usageText() {
  return [
    "Usage: node scripts/build/gpui.mjs <dev|build|install> [options]",
    "",
    "Subcommands:",
    "  dev [desktop-args...]       Run skillport-desktop in debug mode",
    "  build [options]             Build release GPUI package(s) and copy to outputs/",
    "  install [options]           Build and install GPUI package (Windows NSIS /P; macOS falls back to build)",
    "",
    "Build / install options (Windows packaging):",
    "  --smoke                     Use packaging/windows/smoke-identity.json instead of the release identity",
    "  --identity <path>           Use an explicit Windows packaging identity JSON file",
    "  --only <nsis,msi,zip>       Artifact kind(s) to build (default: nsis)",
    "  --skip-build                (install only) Install an existing GPUI NSIS artifact from outputs/",
  ].join("\n");
}

export function parseGpuiArgs(argv) {
  if (!Array.isArray(argv) || argv.length === 0) {
    throw new Error(`Missing subcommand.\n${usageText()}`);
  }

  const [subcommand, ...rest] = argv;
  if (subcommand === "--help" || subcommand === "-h") {
    return { command: "help" };
  }

  if (subcommand === "dev") {
    const extraArgs = rest[0] === "--" ? rest.slice(1) : [...rest];
    return { command: "dev", extraArgs };
  }

  if (subcommand !== "build" && subcommand !== "install") {
    throw new Error(`Unknown subcommand: ${subcommand}.\n${usageText()}`);
  }

  let smoke = false;
  let identityPath;
  let only;
  let skipBuild = false;

  for (let index = 0; index < rest.length; index += 1) {
    const token = rest[index];
    if (token === "--") {
      continue;
    }
    if (token === "--help" || token === "-h") {
      return { command: "help" };
    }
    if (token === "--smoke") {
      smoke = true;
      continue;
    }
    if (token === "--identity") {
      const value = rest[index + 1];
      if (!value || value.startsWith("--")) {
        throw new Error("--identity needs a value");
      }
      identityPath = resolve(value);
      index += 1;
      continue;
    }
    if (token === "--only") {
      const collected = [];
      while (index + 1 < rest.length && !rest[index + 1].startsWith("--")) {
        index += 1;
        for (const piece of rest[index].split(",")) {
          const trimmed = piece.trim();
          if (trimmed.length > 0) {
            collected.push(trimmed);
          }
        }
      }
      if (collected.length === 0) {
        throw new Error("--only needs a value");
      }
      const unknown = collected.filter((kind) => !WINDOWS_KINDS.includes(kind));
      if (unknown.length > 0) {
        throw new Error(`Unknown artifact kind(s): ${unknown.join(", ")}`);
      }
      only = [...new Set(collected)];
      continue;
    }
    if (token === "--skip-build") {
      if (subcommand !== "install") {
        throw new Error("--skip-build is only valid for gpui-install");
      }
      skipBuild = true;
      continue;
    }
    throw new Error(`Unknown argument: ${token}`);
  }

  if (smoke && identityPath) {
    throw new Error("Cannot combine --smoke and --identity");
  }

  const resolvedOnly = only ?? [...DEFAULT_WINDOWS_ONLY];
  if (subcommand === "install" && !resolvedOnly.includes("nsis")) {
    throw new Error("--only must include nsis for gpui-install");
  }

  return {
    command: subcommand,
    smoke,
    identityPath,
    only: resolvedOnly,
    skipBuild,
  };
}

export function buildDevCommand(extraArgs = []) {
  const args = [
    "run",
    "-p",
    "skillport-desktop",
    "--bin",
    "skillport-desktop",
    "--locked",
  ];
  if (extraArgs.length > 0) {
    args.push("--", ...extraArgs);
  }
  return { command: "cargo", args };
}

export function readPackageVersion(repoRoot = defaultRepoRoot) {
  const packageJson = JSON.parse(
    readFileSync(join(repoRoot, "package.json"), "utf8"),
  );
  const version =
    typeof packageJson.version === "string" ? packageJson.version.trim() : "";
  if (!version) {
    throw new Error("package.json is missing a valid version.");
  }
  return version;
}

export function planGpuiBuild({
  platform = process.platform,
  arch = process.arch,
  only = DEFAULT_WINDOWS_ONLY,
  identityPath,
  smoke = false,
  version,
  repoRoot = defaultRepoRoot,
} = {}) {
  const resolvedVersion = version ?? readPackageVersion(repoRoot);

  if (platform === "win32") {
    const resolvedIdentityPath = smoke
      ? SMOKE_IDENTITY_PATH
      : (identityPath ?? RELEASE_IDENTITY_PATH);
    const needsCli = only.some((kind) => kind !== "zip");
    // Build desktop and CLI separately so gpui-pre's serde_json `preserve_order`
    // feature does not unify into the CLI binary.
    const cargoCommands = [
      [
        "build",
        "-p",
        "skillport-desktop",
        "--bin",
        "skillport-desktop",
        "--release",
        "--locked",
      ],
    ];
    if (needsCli) {
      cargoCommands.push([
        "build",
        "-p",
        "skillport-cli",
        "--bin",
        "skillport-cli",
        "--release",
        "--locked",
      ]);
    }
    return {
      platform: "win32",
      version: resolvedVersion,
      only: [...only],
      identityPath: resolvedIdentityPath,
      cargoCommands,
    };
  }

  if (platform === "darwin") {
    const cargoCommands = [];
    for (const target of MACOS_TARGETS) {
      cargoCommands.push([
        "build",
        "-p",
        "skillport-desktop",
        "--bin",
        "skillport-desktop",
        "--release",
        "--locked",
        "--target",
        target,
      ]);
      cargoCommands.push([
        "build",
        "-p",
        "skillport-cli",
        "--bin",
        "skillport-cli",
        "--release",
        "--locked",
        "--target",
        target,
      ]);
    }
    return {
      platform: "darwin",
      version: resolvedVersion,
      cargoCommands,
    };
  }

  if (platform === "linux") {
    const linuxArch = LINUX_ARCH_MAP[arch];
    if (!linuxArch) {
      throw new Error(`Unsupported Linux architecture for GPUI build: ${arch}`);
    }
    return {
      platform: "linux",
      linuxArch,
      version: resolvedVersion,
      cargoCommands: [
        [
          "build",
          "-p",
          "skillport-desktop",
          "--bin",
          "skillport-desktop",
          "--release",
          "--locked",
        ],
        [
          "build",
          "-p",
          "skillport-cli",
          "--bin",
          "skillport-cli",
          "--release",
          "--locked",
        ],
      ],
    };
  }

  throw new Error(`Unsupported platform for GPUI build: ${platform}`);
}

export function copyArtifactsToOutputs(
  artifactPaths,
  {
    repoRoot = defaultRepoRoot,
    outputDir = join(repoRoot, "outputs"),
    log = console.log,
  } = {},
) {
  if (!Array.isArray(artifactPaths) || artifactPaths.length === 0) {
    throw new Error("No GPUI build artifacts were produced.");
  }

  mkdirSync(outputDir, { recursive: true });
  const copied = [];

  for (const sourcePath of artifactPaths) {
    const destination = join(outputDir, basename(sourcePath));
    copyFileSync(sourcePath, destination);
    copied.push(destination);
    log(`[gpui-build] copied ${relative(repoRoot, destination)}`);
  }

  return copied;
}

export function resolveWindowsInstaller({ outputDir, version, identity }) {
  if (!existsSync(outputDir)) {
    throw new Error(`Output directory was not found: ${outputDir}`);
  }

  const expectedName = windowsReleaseAssetNames(
    version,
    identity.artifactPrefix,
  ).nsis;
  const exactPath = join(outputDir, expectedName);
  if (existsSync(exactPath)) {
    return exactPath;
  }

  const prefixPattern = new RegExp(
    `^${escapeRegExp(identity.artifactPrefix)}_.*_windows_x64_nsis\\.exe$`,
    "i",
  );
  const newest = readdirSync(outputDir)
    .filter((entry) => prefixPattern.test(entry))
    .map((entry) => {
      const fullPath = join(outputDir, entry);
      return { fullPath, mtimeMs: statSync(fullPath).mtimeMs };
    })
    .sort((left, right) => right.mtimeMs - left.mtimeMs)[0];

  if (!newest) {
    throw new Error(
      `No GPUI NSIS installer (${expectedName}) was found in: ${outputDir}. Run \`just gpui-build\` first.`,
    );
  }

  return newest.fullPath;
}

function defaultSpawnCommand(command, args, { cwd }) {
  const result = spawnSync(command, args, { cwd, stdio: "inherit" });
  if (result.error) {
    throw result.error;
  }
  return result.status ?? 1;
}

export function runGpuiDev(
  options = {},
  {
    repoRoot = defaultRepoRoot,
    spawnCommand = defaultSpawnCommand,
    log = console.log,
  } = {},
) {
  const invocation = buildDevCommand(options.extraArgs ?? []);
  log(`[gpui-dev] running ${invocation.command} ${invocation.args.join(" ")}`);
  const status = spawnCommand(invocation.command, invocation.args, {
    cwd: repoRoot,
  });
  return { status, invocation };
}

export function runGpuiBuild(
  options = {},
  {
    platform = process.platform,
    arch = process.arch,
    repoRoot = defaultRepoRoot,
    outputDir = join(repoRoot, "outputs"),
    spawnCommand = defaultSpawnCommand,
    buildWindows = buildWindowsArtifacts,
    planUnix = planUnixPackaging,
    buildUnix = buildUnixArtifacts,
    log = console.log,
  } = {},
) {
  const plan = planGpuiBuild({
    platform,
    arch,
    only: options.only ?? DEFAULT_WINDOWS_ONLY,
    identityPath: options.identityPath,
    smoke: options.smoke ?? false,
    version: options.version,
    repoRoot,
  });

  log(`[gpui-build] building GPUI release binaries for ${plan.platform}`);
  for (const cargoArgs of plan.cargoCommands) {
    const status = spawnCommand("cargo", cargoArgs, { cwd: repoRoot });
    if (status !== 0) {
      return { status, plan, copied: [] };
    }
  }

  let artifactPaths = [];
  if (plan.platform === "win32") {
    const { identity, version, built } = buildWindows({
      identity: plan.identityPath,
      binary: DEFAULT_BINARY,
      cliBinary: DEFAULT_CLI_BINARY,
      version: plan.version,
      out: DEFAULT_OUT_DIR,
      only: plan.only,
    });
    log(
      `[gpui-build] packaged ${identity.kind} identity "${identity.productName}" ${version}`,
    );
    artifactPaths = Object.values(built);
  } else {
    const unixPlan = planUnix({
      platform: plan.platform === "darwin" ? "macos" : "linux",
      arch: plan.platform === "linux" ? plan.linuxArch : undefined,
      version: plan.version,
      repoRoot,
    });
    artifactPaths = buildUnix(unixPlan, { repoRoot });
  }

  const copied = copyArtifactsToOutputs(artifactPaths, {
    repoRoot,
    outputDir,
    log,
  });
  return { status: 0, plan, copied };
}

export function runGpuiInstall(
  options = {},
  {
    platform = process.platform,
    arch = process.arch,
    repoRoot = defaultRepoRoot,
    outputDir = join(repoRoot, "outputs"),
    spawnCommand = defaultSpawnCommand,
    buildWindows = buildWindowsArtifacts,
    planUnix = planUnixPackaging,
    buildUnix = buildUnixArtifacts,
    resolveIdentity = loadIdentity,
    log = console.log,
    errorLog = console.error,
  } = {},
) {
  if (platform === "darwin") {
    log(
      "[gpui-install] macOS detected; running just gpui-build instead of installing.",
    );
    const buildResult = runGpuiBuild(options, {
      platform,
      arch,
      repoRoot,
      outputDir,
      spawnCommand,
      buildWindows,
      planUnix,
      buildUnix,
      log,
    });
    return { ...buildResult, delegatedToBuild: true };
  }

  if (platform !== "win32") {
    errorLog(
      "[gpui-install] just gpui-install is only supported on Windows NSIS builds.",
    );
    return { status: 1 };
  }

  if (!options.skipBuild) {
    const buildResult = runGpuiBuild(options, {
      platform,
      arch,
      repoRoot,
      outputDir,
      spawnCommand,
      buildWindows,
      planUnix,
      buildUnix,
      log,
    });
    if (buildResult.status !== 0) {
      return buildResult;
    }
  }

  const identityFile = options.smoke
    ? SMOKE_IDENTITY_PATH
    : (options.identityPath ?? RELEASE_IDENTITY_PATH);
  const identity = resolveIdentity(identityFile);
  const version = options.version ?? readPackageVersion(repoRoot);
  const installerPath = resolveWindowsInstaller({
    outputDir,
    version,
    identity,
  });

  log(`[gpui-install] installing ${installerPath}`);
  const status = spawnCommand(installerPath, ["/P"], { cwd: repoRoot });
  return { status, installerPath };
}

const entryPath = process.argv[1] ? resolve(process.argv[1]) : "";
if (entryPath && import.meta.url === pathToFileURL(entryPath).href) {
  try {
    const parsed = parseGpuiArgs(process.argv.slice(2));
    if (parsed.command === "help") {
      console.log(usageText());
    } else if (parsed.command === "dev") {
      process.exitCode = runGpuiDev(parsed).status;
    } else if (parsed.command === "build") {
      process.exitCode = runGpuiBuild(parsed).status;
    } else if (parsed.command === "install") {
      process.exitCode = runGpuiInstall(parsed).status;
    }
  } catch (error) {
    console.error(
      `[gpui] ${error instanceof Error ? error.message : String(error)}`,
    );
    process.exitCode = 1;
  }
}
