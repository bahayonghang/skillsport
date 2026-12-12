/// <reference types="node" />

import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

type SyncVersionHelpers = {
  parseSyncVersionArgs: (args: string[]) => { check: boolean };
  syncVersion: (options: {
    check?: boolean;
    log?: (message: string) => void;
    rootDir: string;
  }) => { changedFiles: string[]; version: string };
};

// @ts-expect-error The version synchronizer is an ESM Node script outside the TS source tree.
const { parseSyncVersionArgs, syncVersion } = (await import("../../../scripts/check/sync-version.mjs")) as SyncVersionHelpers;

const tempDirs: string[] = [];

const MEMBERS = [
  { name: "skillport", manifest: "src-tauri/Cargo.toml" },
  { name: "skillport-cli", manifest: "crates/skillport-cli/Cargo.toml" },
  { name: "skillport-core", manifest: "crates/skillport-core/Cargo.toml" },
];

function lockFixture(versions: Record<string, string> = {}) {
  const members = MEMBERS.map(
    ({ name }) => `[[package]]\nname = "${name}"\nversion = "${versions[name] ?? "0.0.1"}"\n`,
  );
  return [...members, '[[package]]\nname = "serde"\nversion = "1.0.0"\n'].join("\n");
}

function workspaceManifest(version: string) {
  return [
    '[workspace]\nmembers = ["crates/skillport-core", "crates/skillport-cli", "src-tauri"]\n',
    `[workspace.package]\nversion = "${version}"\nedition = "2021"\n`,
    '[workspace.dependencies]\nserde = { version = "1" }\n',
  ].join("\n");
}

function createFixture(version = "1.2.3") {
  const rootDir = mkdtempSync(join(tmpdir(), "skillport-version-"));
  tempDirs.push(rootDir);
  writeFileSync(join(rootDir, "package.json"), JSON.stringify({ version }, null, 2));
  for (const { name, manifest } of MEMBERS) {
    mkdirSync(join(rootDir, manifest, ".."), { recursive: true });
    writeFileSync(
      join(rootDir, manifest),
      `[package]\nname = "${name}"\nversion.workspace = true\n`,
    );
  }
  writeFileSync(join(rootDir, "src-tauri", "tauri.conf.json"), '{"version":"0.0.1"}\n');
  writeFileSync(join(rootDir, "Cargo.toml"), workspaceManifest("0.0.1"));
  writeFileSync(join(rootDir, "Cargo.lock"), lockFixture());
  return rootDir;
}

function readTargets(rootDir: string) {
  return [
    "src-tauri/tauri.conf.json",
    "Cargo.toml",
    "Cargo.lock",
  ].map((relativePath) => readFileSync(join(rootDir, relativePath), "utf8"));
}

afterEach(() => {
  for (const tempDir of tempDirs.splice(0)) {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

describe("version metadata synchronization", () => {
  it("checks the desktop lock entry after the Tauri shell leaves the workspace", () => {
    const rootDir = createFixture("2.0.0");
    rmSync(join(rootDir, "src-tauri"), { recursive: true });
    const desktop = "crates/skillport-desktop";
    mkdirSync(join(rootDir, desktop));
    writeFileSync(join(rootDir, desktop, "Cargo.toml"),
      '[package]\nname = "skillport-desktop"\nversion.workspace = true\n');
    writeFileSync(join(rootDir, "Cargo.toml"), workspaceManifest("2.0.0").replace("src-tauri", desktop));
    writeFileSync(join(rootDir, "Cargo.lock"),
      lockFixture({ "skillport-cli": "2.0.0", "skillport-core": "2.0.0" }).replace('"skillport"', '"skillport-desktop"'));

    const check = () => syncVersion({ rootDir, check: true, log: () => undefined });
    expect(check).toThrow(/not synced to 2\.0\.0: Cargo\.lock/);
    expect(syncVersion({ rootDir, log: () => undefined }).changedFiles).toEqual(["Cargo.lock"]);
    expect(check().changedFiles).toEqual([]);
  });

  it("auto-syncs version before local ci/check while keeping CI read-only", () => {
    const justfile = readFileSync("justfile", "utf8");
    const packageJson = JSON.parse(readFileSync("package.json", "utf8")) as {
      scripts: Record<string, string>;
    };

    expect(justfile).toMatch(/version-check:\r?\n\s+pnpm version:check/);
    expect(justfile).toMatch(/sync-version:\r?\n\s+node scripts\/check\/sync-version\.mjs/);
    expect(justfile).toMatch(/ci: sync-version\r?\n\s+node scripts\/check\/run-ci\.mjs/);
    expect(justfile).toMatch(/check: sync-version\r?\n\s+node scripts\/check\/run-ci\.mjs --lane quick/);
    expect(packageJson.scripts["version:check"]).toBe("node scripts/check/sync-version.mjs --check");
  });

  it("reports every drift in check mode without writing files", () => {
    const rootDir = createFixture();
    const before = readTargets(rootDir);

    expect(() => syncVersion({ rootDir, check: true, log: () => undefined })).toThrowError(
      /src-tauri\/tauri\.conf\.json, Cargo\.toml, Cargo\.lock/,
    );
    expect(readTargets(rootDir)).toEqual(before);
  });

  it("syncs the workspace package version and every member lock entry", () => {
    const rootDir = createFixture();

    expect(syncVersion({ rootDir, log: () => undefined })).toEqual({
      changedFiles: [
        "src-tauri/tauri.conf.json",
        "Cargo.toml",
        "Cargo.lock",
      ],
      version: "1.2.3",
    });
    expect(readTargets(rootDir)).toEqual([
      '{"version":"1.2.3"}\n',
      workspaceManifest("1.2.3"),
      lockFixture({ skillport: "1.2.3", "skillport-cli": "1.2.3", "skillport-core": "1.2.3" }),
    ]);
  });

  it("follows the workspace members list instead of a fixed package set", () => {
    const rootDir = createFixture();
    writeFileSync(
      join(rootDir, "Cargo.toml"),
      workspaceManifest("0.0.1").replace(
        '["crates/skillport-core", "crates/skillport-cli", "src-tauri"]',
        '[\n  "src-tauri",\n]',
      ),
    );
    writeFileSync(
      join(rootDir, "Cargo.lock"),
      '[[package]]\nname = "skillport"\nversion = "0.0.1"\n',
    );

    syncVersion({ rootDir, log: () => undefined });

    expect(readFileSync(join(rootDir, "Cargo.lock"), "utf8")).toBe(
      '[[package]]\nname = "skillport"\nversion = "1.2.3"\n',
    );
  });

  it("rejects a workspace member that pins its own version", () => {
    const rootDir = createFixture();
    writeFileSync(
      join(rootDir, "crates", "skillport-core", "Cargo.toml"),
      '[package]\nname = "skillport-core"\nversion = "0.0.1"\n',
    );

    expect(() => syncVersion({ rootDir, check: true, log: () => undefined })).toThrowError(
      /crates\/skillport-core\/Cargo\.toml must inherit version\.workspace = true/,
    );
  });

  it("fails when a member package is missing from Cargo.lock", () => {
    const rootDir = createFixture();
    writeFileSync(
      join(rootDir, "Cargo.lock"),
      lockFixture().replace('name = "skillport-cli"', 'name = "other-cli"'),
    );

    expect(() => syncVersion({ rootDir, log: () => undefined })).toThrowError(
      "Cargo.lock package version for skillport-cli was not found.",
    );
  });

  it("passes a clean check without modifying metadata", () => {
    const rootDir = createFixture();
    syncVersion({ rootDir, log: () => undefined });
    const before = readTargets(rootDir);

    expect(syncVersion({ rootDir, check: true, log: () => undefined })).toEqual({
      changedFiles: [],
      version: "1.2.3",
    });
    expect(readTargets(rootDir)).toEqual(before);
  });

  it("parses only the supported check flag", () => {
    expect(parseSyncVersionArgs([])).toEqual({ check: false });
    expect(parseSyncVersionArgs(["--check"])).toEqual({ check: true });
    expect(() => parseSyncVersionArgs(["--write"])).toThrowError(/Unknown argument: --write/);
  });

  it("fails when package.json has no valid version", () => {
    const rootDir = createFixture("  ");
    expect(() => syncVersion({ rootDir, check: true })).toThrowError(
      "package.json is missing a valid version.",
    );
  });
});
