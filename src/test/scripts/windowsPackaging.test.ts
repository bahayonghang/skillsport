/// <reference types="node" />

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { describe, expect, it } from "vitest";

type Identity = Record<string, unknown> & {
  identitySha256: string;
  kind: "release" | "test";
  productName: string;
  identifier: string;
  publisher: string;
  mainBinaryName: string;
  artifactPrefix: string;
  deepLinkSchemes: string[];
  wix: { language: string; upgradeCode: string };
  nsis: { installMode: string };
};

type IdentityHelpers = {
  loadIdentity: (file: string) => Identity;
  classifyIdentity: (candidate: Record<string, unknown>, release: Record<string, unknown>) => "release" | "test";
  RELEASE_IDENTITY_PATH: string;
  SMOKE_IDENTITY_PATH: string;
  REPO_ROOT: string;
};

type ArtifactHelpers = {
  expectedReleaseAssets: (version: string) => string[];
  windowsReleaseAssetNames: (version: string, prefix?: string) => {
    nsis: string;
    nsisSignature: string;
    msi: string;
    zip: string;
  };
};

type BuildHelpers = {
  parseArgs: (argv: string[]) => { binary: string; cliBinary: string; only: string[] };
  DEFAULT_BINARY: string;
  DEFAULT_CLI_BINARY: string;
};

type ZipHelpers = {
  createZip: (entries: { name: string; data: Buffer; modified: Date }[]) => Buffer;
};

// @ts-expect-error ESM Node script outside the TS source tree.
const identityModule = await import("../../../scripts/release/windows-identity.mjs");
// @ts-expect-error ESM Node script outside the TS source tree.
const artifactModule = await import("../../../scripts/release/release-artifacts.mjs");
// @ts-expect-error ESM Node script outside the TS source tree.
const zipModule = await import("../../../scripts/release/portable-zip.mjs");
const { loadIdentity, classifyIdentity, RELEASE_IDENTITY_PATH, SMOKE_IDENTITY_PATH, REPO_ROOT } =
  identityModule as IdentityHelpers;
const { expectedReleaseAssets, windowsReleaseAssetNames } = artifactModule as ArtifactHelpers;
const { createZip } = zipModule as ZipHelpers;
// @ts-expect-error ESM Node script outside the TS source tree.
const buildModule = await import("../../../scripts/release/build-windows-artifacts.mjs");
const { parseArgs, DEFAULT_BINARY, DEFAULT_CLI_BINARY } = buildModule as BuildHelpers;

const release = loadIdentity(RELEASE_IDENTITY_PATH);
const smoke = loadIdentity(SMOKE_IDENTITY_PATH);
const rawRelease = JSON.parse(fs.readFileSync(RELEASE_IDENTITY_PATH, "utf8")) as Record<string, unknown>;
const tauriConfigPath = path.join(REPO_ROOT, "src-tauri", "tauri.conf.json");

describe("Windows packaging identity", () => {
  it.skipIf(process.platform !== "win32")("checks installer metadata before any install or cleanup", { timeout: 30_000 }, () => {
    const result = spawnSync("powershell.exe", [
      "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
      path.join(REPO_ROOT, "src/test/fixtures/windowsInstallerPreflight.ps1"),
    ], { encoding: "utf8" });
    expect(result.status, result.stderr).toBe(0);
    expect(result.stdout).toContain("Installer preflight fixtures passed.");
  });

  it("binds each installer to its identity, independent of the JSON file name", () => {
    const data = fs.readFileSync(SMOKE_IDENTITY_PATH, "utf8");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "skillport-identity-"));
    try {
      const copy = path.join(dir, "renamed.json");
      fs.writeFileSync(copy, JSON.stringify(JSON.parse(data)));
      expect(smoke.identitySha256).toMatch(/^[0-9a-f]{64}$/);
      expect(loadIdentity(copy).identitySha256).toEqual(smoke.identitySha256);
      expect(smoke.identitySha256).not.toEqual(release.identitySha256);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("classifies the release and the smoke identity", () => {
    expect(release.kind).toBe("release");
    expect(smoke.kind).toBe("test");
  });

  // A test identity that shares any identity field with the release would
  // overwrite or uninstall the installed SkillPort (install dir, uninstall
  // key, protocol key, MSI upgrade code, artifact names).
  it.each([
    ["productName", "SkillPort"],
    ["identifier", "com.bahayonghang.skillport"],
    ["artifactPrefix", "skillport"],
    ["deepLinkSchemes", ["skillport"]],
    ["wix", { language: "en-US", upgradeCode: "28d41c68-f4a4-5134-b959-34babea58f7f" }],
  ])("refuses a test identity that reuses the release %s", (field, value) => {
    const smokeRaw = JSON.parse(fs.readFileSync(SMOKE_IDENTITY_PATH, "utf8")) as Record<string, unknown>;
    expect(() => classifyIdentity({ ...smokeRaw, [field]: value }, rawRelease)).toThrow(/mixes/);
  });

  it("refuses a release identity that drifts in any field", () => {
    expect(() => classifyIdentity({ ...rawRelease, homepage: "https://example.invalid" }, rawRelease)).toThrow(
      /release identity/,
    );
    expect(classifyIdentity(rawRelease, rawRelease)).toBe("release");
  });

  // spec §6.3: the 2.0 values are the 1.x ones, read from the 1.x config.
  // W3-08 deletes src-tauri; the values stay recorded in spec §6.3.
  it.skipIf(!fs.existsSync(tauriConfigPath))("matches the 1.x tauri.conf.json identity", () => {
    const tauri = JSON.parse(fs.readFileSync(tauriConfigPath, "utf8"));
    expect(release.productName).toBe(tauri.productName);
    expect(release.identifier).toBe(tauri.identifier);
    expect(release.mainBinaryName).toBe(tauri.mainBinaryName);
    expect(release.publisher).toBe(tauri.bundle.publisher);
    expect(release.homepage).toBe(tauri.bundle.homepage);
    expect(release.shortDescription).toBe(tauri.bundle.shortDescription);
    expect(release.longDescription).toBe(tauri.bundle.longDescription);
    expect(path.resolve(REPO_ROOT, release.licenseFile as string)).toBe(
      path.resolve(REPO_ROOT, "src-tauri", tauri.bundle.licenseFile),
    );
    expect(path.resolve(REPO_ROOT, release.icon as string)).toBe(
      path.resolve(REPO_ROOT, "src-tauri", tauri.bundle.windows.nsis.installerIcon),
    );
    expect(release.allowDowngrades).toBe(tauri.bundle.windows.allowDowngrades);
    expect(release.nsis.installMode).toBe(tauri.bundle.windows.nsis.installMode);
    expect(release.wix).toEqual(tauri.bundle.windows.wix);
    expect(release.deepLinkSchemes).toEqual(tauri.plugins["deep-link"].desktop.schemes);
  });

  it("keeps the exe resource identity in step with the release identity", () => {
    const build = fs.readFileSync(
      path.join(REPO_ROOT, "crates", "skillport-desktop", "build-support", "windows_resources.rs"),
      "utf8",
    );
    expect(build).toContain(`const PRODUCT_NAME: &str = "${release.productName}";`);
    expect(build).toContain(`const COMPANY_NAME: &str = "${release.publisher}";`);
    expect(build).toContain(`const ORIGINAL_FILENAME: &str = "${release.mainBinaryName}.exe";`);
    expect(build).toContain(`const ICON_PATH: &str = "../../${release.icon}";`);
  });

  // spec §6.1 / §6.3 item 4: packaging never touches the app data directory.
  it("never references the app data directory in packaging sources", () => {
    const packagingDir = path.join(REPO_ROOT, "packaging", "windows");
    const files = fs.readdirSync(packagingDir, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => path.join(entry.parentPath, entry.name));
    expect(files.length).toBeGreaterThan(10);
    for (const file of files) {
      const text = fs.readFileSync(file, "latin1");
      expect(text, file).not.toMatch(/skillsmanage|\$PROFILE|USERPROFILE|\$HOME\b/i);
    }
  });
});

describe("Windows release artifact names", () => {
  it("are the Windows entries of the release inventory", () => {
    const names = windowsReleaseAssetNames("2.0.0");
    expect(names).toEqual({
      nsis: "skillport_2.0.0_windows_x64_nsis.exe",
      nsisSignature: "skillport_2.0.0_windows_x64_nsis.exe.sig",
      msi: "skillport_2.0.0_windows_x64.msi",
      zip: "skillport_2.0.0_windows_x64.zip",
    });
    expect(expectedReleaseAssets("2.0.0")).toEqual(expect.arrayContaining(Object.values(names)));
  });

  it("use the identity's artifact prefix for test identities", () => {
    expect(windowsReleaseAssetNames("2.0.0", smoke.artifactPrefix).nsis).toBe(
      `${smoke.artifactPrefix}_2.0.0_windows_x64_nsis.exe`,
    );
    expect(smoke.artifactPrefix).not.toBe(release.artifactPrefix);
  });
});

// The 1.x installers shipped skillport-cli.exe next to the app; 2.0 takes it
// from the skillport-cli crate's release build.
describe("build-windows-artifacts arguments", () => {
  it("defaults to the desktop and CLI release binaries", () => {
    const options = parseArgs([]);
    expect(options.binary).toBe(DEFAULT_BINARY);
    expect(options.cliBinary).toBe(DEFAULT_CLI_BINARY);
    expect(path.basename(DEFAULT_CLI_BINARY)).toBe("skillport-cli.exe");
    expect(options.only).toEqual(["nsis", "msi", "zip"]);
  });

  it("takes another CLI binary and rejects unknown flags", () => {
    expect(parseArgs(["--cli-binary", "cli.exe"]).cliBinary).toBe(path.resolve("cli.exe"));
    expect(() => parseArgs(["--cli", "cli.exe"])).toThrow(/Unknown argument/);
    expect(() => parseArgs(["--only", "appx"])).toThrow(/Unknown artifact kind/);
  });
});

/** Minimal ZIP reader for the test: central directory -> inflated entries. */
function readZip(buffer: Buffer) {
  const eocd = buffer.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  const count = buffer.readUInt16LE(eocd + 10);
  let offset = buffer.readUInt32LE(eocd + 16);
  const entries = [];
  for (let index = 0; index < count; index += 1) {
    expect(buffer.readUInt32LE(offset)).toBe(0x02014b50);
    const method = buffer.readUInt16LE(offset + 10);
    const crc = buffer.readUInt32LE(offset + 16);
    const compressedSize = buffer.readUInt32LE(offset + 20);
    const nameLength = buffer.readUInt16LE(offset + 28);
    const extraLength = buffer.readUInt16LE(offset + 30);
    const commentLength = buffer.readUInt16LE(offset + 32);
    const localOffset = buffer.readUInt32LE(offset + 42);
    const name = buffer.toString("utf8", offset + 46, offset + 46 + nameLength);
    const localNameLength = buffer.readUInt16LE(localOffset + 26);
    const localExtraLength = buffer.readUInt16LE(localOffset + 28);
    const start = localOffset + 30 + localNameLength + localExtraLength;
    const raw = buffer.subarray(start, start + compressedSize);
    const data = method === 8 ? zlib.inflateRawSync(raw) : raw;
    entries.push({ name, data, crc, method });
    offset += 46 + nameLength + extraLength + commentLength;
  }
  return entries;
}

describe("portable ZIP", () => {
  it("holds skillport.exe at the archive root, deflated with a valid CRC", () => {
    const data = Buffer.from("MZ".padEnd(4096, "x"));
    const zip = createZip([{ name: "skillport.exe", data, modified: new Date(2026, 11, 8, 12, 0, 0) }]);
    const entries = readZip(zip);
    expect(entries.map((entry) => entry.name)).toEqual(["skillport.exe"]);
    expect(entries[0].method).toBe(8);
    expect(entries[0].data.equals(data)).toBe(true);
    expect(entries[0].crc).toBe(zlib.crc32(data));
  });

  it("is byte-for-byte reproducible for the same input", () => {
    const entry = { name: "skillport.exe", data: Buffer.from("same"), modified: new Date(2026, 0, 2, 3, 4, 6) };
    expect(createZip([entry]).equals(createZip([entry]))).toBe(true);
  });

  it("opens with the Windows archive tooling", () => {
    // tar (bsdtar) ships with Windows 10+ and reads ZIP; skip elsewhere.
    if (process.platform !== "win32") return;
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "skillport-zip-"));
    try {
      const data = Buffer.from("portable");
      const zipPath = path.join(dir, "portable.zip");
      fs.writeFileSync(zipPath, createZip([{ name: "skillport.exe", data, modified: new Date() }]));
      const out = path.join(dir, "out");
      fs.mkdirSync(out);
      // Windows' own bsdtar; a Git for Windows GNU tar earlier on PATH cannot read ZIP.
      const tar = path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
      const { status } = spawnSync(tar, ["-xf", zipPath, "-C", out]);
      expect(status).toBe(0);
      expect(fs.readFileSync(path.join(out, "skillport.exe")).equals(data)).toBe(true);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});
