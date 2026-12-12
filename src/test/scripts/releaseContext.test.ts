/// <reference types="node" />

import { describe, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

type ExecOptions = {
  timeoutMs?: number;
  maxBuffer?: number;
};

type ExecFn = (command: string, args: string[], cwd: string, options?: ExecOptions) => string;

type CargoMetadata = {
  packages: { id: string; name: string; version: string }[];
  workspace_members: string[];
};

type ReleaseContextHelpers = {
  resolveRehearsalContext: (args: { sha: string; cwd: string; exec: ExecFn }) => { version: string };
  resolveReleaseContext: (args: { tag: string; cwd: string; exec: ExecFn }) => { version: string };
  parseReleaseTag: (tag: string) => { tag: string; version: string };
  resolveReleaseTag: (args: {
    tag: string;
    cwd: string;
    exec?: ExecFn;
  }) => { tag: string; version: string; sha: string };
  validateVersionSet: (versions: {
    tag: string;
    packageVersion: string;
    tauriVersion: string;
    cargoVersion: string;
  }) => { tag: string; version: string };
  resolveRehearsalRef: (args: {
    sha: string;
    cwd: string;
    exec?: ExecFn;
  }) => { sha: string };
  assertReleasableShell: (args: { version: string; hasTauriShell: boolean }) => void;
  cargoWorkspaceVersion: (metadata: CargoMetadata) => string;
  readCargoWorkspaceVersion: (args: { cwd: string; exec: ExecFn }) => string;
  run: ExecFn;
  RESOLVER_SUBPROCESS_TIMEOUT_MS: number;
  RESOLVER_OUTPUT_CAP_BYTES: number;
};

// @ts-expect-error The release context helper is an ESM Node script outside the TS source tree.
const releaseContextModule = await import("../../../scripts/release/release-context.mjs");
const {
  parseReleaseTag,
  resolveReleaseTag,
  resolveRehearsalRef,
  resolveRehearsalContext,
  resolveReleaseContext,
  validateVersionSet,
  assertReleasableShell,
  cargoWorkspaceVersion,
  readCargoWorkspaceVersion,
  run,
  RESOLVER_SUBPROCESS_TIMEOUT_MS,
  RESOLVER_OUTPUT_CAP_BYTES,
} = releaseContextModule as ReleaseContextHelpers;

describe("release context", () => {
  it("rehearses the GPUI workspace during migration and blocks publication until cutover", () => {
    const cwd = mkdtempSync(join(tmpdir(), "skillport-context-"));
    const sha = "a".repeat(40);
    const members = ["skillport-desktop", "skillport-cli", "skillport-core"];
    const exec: ExecFn = (command) => command === "git" ? sha : JSON.stringify({
      packages: members.map((name) => ({ name, id: name, version: "2.0.0" })),
      workspace_members: members,
    });
    const config = join(cwd, "src-tauri", "tauri.conf.json");
    const publish = () => resolveReleaseContext({ tag: "v2.0.0", cwd, exec });
    const rehearse = () => resolveRehearsalContext({ sha, cwd, exec });
    try {
      writeFileSync(join(cwd, "package.json"), '{"version":"2.0.0"}');
      expect(publish().version).toBe("2.0.0");
      expect(rehearse().version).toBe("2.0.0");
      mkdirSync(join(cwd, "src-tauri"));
      members.push("skillport");
      writeFileSync(config, '{"version":"2.0.0"}');
      expect(rehearse().version).toBe("2.0.0");
      expect(publish).toThrow(/Tauri shell/);
      writeFileSync(config, '{"version":"1.1.4"}');
      expect(rehearse).toThrow(/tauri\.conf\.json version mismatch/);
      writeFileSync(config, '{"version":"2.0.0"}');
      members.shift();
      expect(rehearse).toThrow(/skillport-desktop/);
      members[0] = "skillport-desktop";
      expect(rehearse).toThrow(/skillport-cli/);
    } finally {
      rmSync(cwd, { recursive: true, force: true });
    }
  });

  it("accepts explicit semver tags and derives the version", () => {
    expect(parseReleaseTag("v1.2.3")).toEqual({ tag: "v1.2.3", version: "1.2.3" });
    expect(parseReleaseTag("v1.2.3-rc.1")).toEqual({
      tag: "v1.2.3-rc.1",
      version: "1.2.3-rc.1",
    });
  });

  it.each(["1.2.3", "v01.2.3", "main", "", "v1.2"])("rejects invalid tag %s", (tag) => {
    expect(() => parseReleaseTag(tag)).toThrow(/v<semver>/);
  });

  it("requires every package version to match the frozen tag", () => {
    expect(() =>
      validateVersionSet({
        tag: "v1.2.3",
        packageVersion: "1.2.3",
        tauriVersion: "1.2.4",
        cargoVersion: "1.2.3",
      }),
    ).toThrow(/tauri\.conf\.json version mismatch/);
  });

  it("reads one Cargo version from every workspace member", () => {
    const member = (name: string, version: string) => ({ id: `${name}-id`, name, version });
    const metadata = (coreVersion: string): CargoMetadata => ({
      packages: [
        member("skillport", "1.2.3"),
        member("skillport-core", coreVersion),
        member("serde", "1.0.0"),
      ],
      workspace_members: ["skillport-id", "skillport-core-id"],
    });

    expect(cargoWorkspaceVersion(metadata("1.2.3"))).toBe("1.2.3");
    expect(() => cargoWorkspaceVersion(metadata("1.2.4"))).toThrow(
      /Cargo workspace members disagree on version: skillport@1\.2\.3, skillport-core@1\.2\.4/,
    );
    expect(() =>
      cargoWorkspaceVersion({ ...metadata("1.2.3"), workspace_members: ["skillport-core-id"] }),
    ).toThrow(/does not contain the skillport package/);
  });

  it("queries locked metadata from the workspace root manifest", () => {
    const calls: string[][] = [];
    const version = readCargoWorkspaceVersion({
      cwd: "repo",
      exec: (_command, args) => {
        calls.push(args);
        return JSON.stringify({
          packages: [{ id: "skillport-id", name: "skillport", version: "1.2.3" }],
          workspace_members: ["skillport-id"],
        });
      },
    });

    expect(version).toBe("1.2.3");
    expect(calls).toEqual([
      ["metadata", "--manifest-path", "Cargo.toml", "--locked", "--no-deps", "--format-version", "1"],
    ]);
  });

  it("refuses to publish 2.x from the Tauri shell and allows it after the GPUI cutover", () => {
    expect(() => assertReleasableShell({ version: "2.0.0", hasTauriShell: true })).toThrow(
      /must ship from the GPUI desktop crate/,
    );
    expect(() => assertReleasableShell({ version: "2.0.0-beta.1", hasTauriShell: true })).toThrow(
      /Tauri shell/,
    );
    expect(() => assertReleasableShell({ version: "1.1.4", hasTauriShell: true })).not.toThrow();
    expect(() => assertReleasableShell({ version: "2.0.0", hasTauriShell: false })).not.toThrow();

  });

  it("uses a peeled tag commit, origin/main ancestry, and locked Cargo metadata", () => {
    const calls: string[][] = [];
    expect(resolveReleaseTag({
      tag: "v1.2.3",
      cwd: "repo",
      exec: (_command, args) => {
        calls.push(args);
        return args[0] === "rev-parse" ? "abc123" : "";
      },
    })).toEqual({ tag: "v1.2.3", version: "1.2.3", sha: "abc123" });
    expect(calls).toEqual([
      ["rev-parse", "v1.2.3^{commit}"],
      ["merge-base", "--is-ancestor", "abc123", "origin/main"],
    ]);

    const source = readFileSync("scripts/release/release-context.mjs", "utf8");
    expect(source).toContain('"--locked"');
  });

  it("accepts only an exact main-ancestor SHA for manual rehearsal", () => {
    const sha = "a".repeat(40);
    expect(resolveRehearsalRef({
      sha,
      cwd: "repo",
      exec: (_command, args) => args[0] === "rev-parse" ? sha : "",
    })).toEqual({ sha });
    expect(() => resolveRehearsalRef({ sha: "main", cwd: "repo", exec: () => "" })).toThrow(/40-character/);
  });

  it("bounds resolver subprocesses and maps timeout without waiting for the job", () => {
    expect(RESOLVER_SUBPROCESS_TIMEOUT_MS).toBe(120_000);
    expect(RESOLVER_OUTPUT_CAP_BYTES).toBe(1_048_576);
    const started = Date.now();
    expect(() =>
      run(process.execPath, ["-e", "setTimeout(() => {}, 60_000)"], process.cwd(), { timeoutMs: 400 }),
    ).toThrow(/release-context: .+ timed out after 400ms\./);
    expect(Date.now() - started).toBeLessThan(10_000);
  }, 15_000);

  it("maps oversized resolver output to a staged error", () => {
    expect(() =>
      run(process.execPath, ["-e", "process.stdout.write('x'.repeat(65536))"], process.cwd(), { maxBuffer: 1024 }),
    ).toThrow(/release-context: .+ output exceeded 1024 bytes\./);
  });
});
