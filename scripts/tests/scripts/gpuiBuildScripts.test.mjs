import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync, } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { afterEach, describe, expect, it, createFn } from "../lib/test-helpers.mjs";
const gpui = (await import("../../build/gpui.mjs"));
const tempDirs = [];
function createTempRepo(version = "2.0.0") {
    const dir = mkdtempSync(join(tmpdir(), "skillport-gpui-script-"));
    tempDirs.push(dir);
    writeFileSync(join(dir, "package.json"), JSON.stringify({ version }, null, 2));
    return dir;
}
afterEach(() => {
    for (const dir of tempDirs.splice(0)) {
        rmSync(dir, { recursive: true, force: true });
    }
});
describe("GPUI justfile recipes and build scripts", () => {
    it("declares gpui-dev, gpui-build, and gpui-install while keeping sync-version first", () => {
        const justfile = readFileSync("justfile", "utf8");
        const publicRecipes = [...justfile.matchAll(/^([a-z][a-z0-9-]*)(?:\s[^:=]*)?:(?!=)/gm)].map((match) => match[1]);
        expect(publicRecipes[0]).toBe("sync-version");
        expect(justfile).toMatch(/dev \*args:\r?\n\s+node scripts\/build\/gpui\.mjs dev \{\{args\}\}/);
        expect(justfile).toMatch(/build \*args: sync-version\r?\n\s+node scripts\/build\/gpui\.mjs build \{\{args\}\}/);
        expect(justfile).toMatch(/install \*args: sync-version\r?\n\s+node scripts\/build\/gpui\.mjs install \{\{args\}\}/);
        expect(justfile).toMatch(/gpui-dev \*args:\r?\n\s+node scripts\/build\/gpui\.mjs dev \{\{args\}\}/);
        expect(justfile).toMatch(/gpui-build \*args: sync-version\r?\n\s+node scripts\/build\/gpui\.mjs build \{\{args\}\}/);
        expect(justfile).toMatch(/gpui-install \*args: sync-version\r?\n\s+node scripts\/build\/gpui\.mjs install \{\{args\}\}/);
        expect(justfile).toMatch(/help:\r?\n\s+@just --list/);
    });
    it("parses dev, build, and install CLI arguments including PowerShell comma-split --only", () => {
        expect(gpui.parseGpuiArgs(["dev"])).toEqual({ command: "dev", extraArgs: [] });
        expect(gpui.parseGpuiArgs(["dev", "--gallery"])).toEqual({
            command: "dev",
            extraArgs: ["--gallery"],
        });
        expect(gpui.parseGpuiArgs(["dev", "--", "--gallery", "--data-dir", "D:/tmp"])).toEqual({
            command: "dev",
            extraArgs: ["--gallery", "--data-dir", "D:/tmp"],
        });
        expect(gpui.parseGpuiArgs(["build"])).toEqual({
            command: "build",
            smoke: false,
            identityPath: undefined,
            only: ["nsis"],
            skipBuild: false,
        });
        expect(gpui.parseGpuiArgs(["build", "--smoke", "--only", "nsis,msi,zip"])).toEqual({
            command: "build",
            smoke: true,
            identityPath: undefined,
            only: ["nsis", "msi", "zip"],
            skipBuild: false,
        });
        expect(gpui.parseGpuiArgs(["build", "--only", "nsis", "msi", "zip"])).toEqual({
            command: "build",
            smoke: false,
            identityPath: undefined,
            only: ["nsis", "msi", "zip"],
            skipBuild: false,
        });
        expect(gpui.parseGpuiArgs(["build", "--identity", "packaging/windows/smoke-identity.json"])).toEqual({
            command: "build",
            smoke: false,
            identityPath: resolve("packaging/windows/smoke-identity.json"),
            only: ["nsis"],
            skipBuild: false,
        });
        expect(gpui.parseGpuiArgs(["install", "--smoke", "--skip-build"])).toEqual({
            command: "install",
            smoke: true,
            identityPath: undefined,
            only: ["nsis"],
            skipBuild: true,
        });
        expect(() => gpui.parseGpuiArgs(["install", "--only", "zip"])).toThrow(/--only must include nsis/);
        expect(() => gpui.parseGpuiArgs(["build", "--smoke", "--identity", "x.json"])).toThrow(/Cannot combine --smoke and --identity/);
        expect(() => gpui.parseGpuiArgs(["build", "--skip-build"])).toThrow(/only valid for gpui-install/);
        expect(() => gpui.parseGpuiArgs(["build", "--only", "bogus"])).toThrow(/Unknown artifact kind/);
        expect(() => gpui.parseGpuiArgs(["build", "--unknown"])).toThrow(/Unknown argument/);
    });
    it("builds cargo run invocations for gpui-dev with isolated desktop package", () => {
        expect(gpui.buildDevCommand()).toEqual({
            command: "cargo",
            args: ["run", "-p", "skillport-desktop", "--bin", "skillport", "--locked"],
        });
        expect(gpui.buildDevCommand(["--gallery"])).toEqual({
            command: "cargo",
            args: [
                "run",
                "-p",
                "skillport-desktop",
                "--bin",
                "skillport",
                "--locked",
                "--",
                "--gallery",
            ],
        });
    });
    it("plans separate desktop and CLI Cargo builds per platform to prevent feature unification", () => {
        const winDefault = gpui.planGpuiBuild({ platform: "win32", version: "2.0.0" });
        expect(winDefault.cargoCommands).toEqual([
            ["build", "-p", "skillport-desktop", "--bin", "skillport", "--release", "--locked"],
            ["build", "-p", "skillport-cli", "--bin", "skillport-cli", "--release", "--locked"],
        ]);
        expect(winDefault.identityPath?.replace(/\\/g, "/")).toMatch(/packaging\/windows\/skillport\.json$/);
        const winSmoke = gpui.planGpuiBuild({ platform: "win32", version: "2.0.0", smoke: true });
        expect(winSmoke.identityPath?.replace(/\\/g, "/")).toMatch(/packaging\/windows\/smoke-identity\.json$/);
        const winZipOnly = gpui.planGpuiBuild({ platform: "win32", version: "2.0.0", only: ["zip"] });
        expect(winZipOnly.cargoCommands).toEqual([
            ["build", "-p", "skillport-desktop", "--bin", "skillport", "--release", "--locked"],
        ]);
        const macPlan = gpui.planGpuiBuild({ platform: "darwin", version: "2.0.0" });
        expect(macPlan.cargoCommands).toHaveLength(4);
        expect(macPlan.cargoCommands[0]).toContain("aarch64-apple-darwin");
        expect(macPlan.cargoCommands[3]).toContain("x86_64-apple-darwin");
        const linuxX64 = gpui.planGpuiBuild({ platform: "linux", arch: "x64", version: "2.0.0" });
        expect(linuxX64.linuxArch).toBe("x86_64");
        expect(linuxX64.cargoCommands).toHaveLength(2);
        const linuxArm = gpui.planGpuiBuild({ platform: "linux", arch: "arm64", version: "2.0.0" });
        expect(linuxArm.linuxArch).toBe("arm64");
        expect(() => gpui.planGpuiBuild({ platform: "linux", arch: "ia32", version: "2.0.0" })).toThrow(/Unsupported Linux architecture/);
        expect(() => gpui.planGpuiBuild({ platform: "freebsd", version: "2.0.0" })).toThrow(/Unsupported platform/);
    });
    it("resolves the matching Windows GPUI NSIS installer and ignores 1.x or other identities", () => {
        const repo = createTempRepo("2.0.0");
        const outputDir = join(repo, "outputs");
        mkdirSync(outputDir, { recursive: true });
        writeFileSync(join(outputDir, "SkillPort_2.0.0_x64-setup.exe"), "legacy");
        writeFileSync(join(outputDir, "skillport-smoke_2.0.0_windows_x64_nsis.exe"), "smoke");
        expect(() => gpui.resolveWindowsInstaller({
            outputDir,
            version: "2.0.0",
            identity: { artifactPrefix: "skillport" },
        })).toThrow(/skillport_2\.0\.0_windows_x64_nsis\.exe/);
        expect(gpui.resolveWindowsInstaller({
            outputDir,
            version: "2.0.0",
            identity: { artifactPrefix: "skillport-smoke" },
        })).toBe(join(outputDir, "skillport-smoke_2.0.0_windows_x64_nsis.exe"));
        const olderRelease = join(outputDir, "skillport_1.9.0_windows_x64_nsis.exe");
        const exactRelease = join(outputDir, "skillport_2.0.0_windows_x64_nsis.exe");
        writeFileSync(olderRelease, "old");
        utimesSync(olderRelease, new Date(1000), new Date(1000));
        writeFileSync(exactRelease, "exact");
        expect(gpui.resolveWindowsInstaller({
            outputDir,
            version: "2.0.0",
            identity: { artifactPrefix: "skillport" },
        })).toBe(exactRelease);
    });
    it("copies Windows GPUI artifacts to outputs without deleting 1.x installers and installs with /P", () => {
        const repo = createTempRepo("2.0.0");
        const outputDir = join(repo, "outputs");
        const stagingDir = join(repo, "staged");
        mkdirSync(outputDir, { recursive: true });
        mkdirSync(stagingDir, { recursive: true });
        const legacyInstaller = join(outputDir, "SkillPort_1.1.3_x64-setup.exe");
        writeFileSync(legacyInstaller, "legacy");
        const stagedNsis = join(stagingDir, "skillport_2.0.0_windows_x64_nsis.exe");
        writeFileSync(stagedNsis, "gpui-nsis");
        const spawned = [];
        const spawnCommand = createFn((command, args) => {
            spawned.push({ command, args });
            return 0;
        });
        const buildWindows = createFn(() => ({
            identity: { kind: "release", productName: "SkillPort", artifactPrefix: "skillport" },
            version: "2.0.0",
            built: { nsis: stagedNsis },
        }));
        const resolveIdentity = createFn(() => ({
            kind: "release",
            productName: "SkillPort",
            artifactPrefix: "skillport",
        }));
        const installResult = gpui.runGpuiInstall({ only: ["nsis"], smoke: false, skipBuild: false }, {
            platform: "win32",
            repoRoot: repo,
            outputDir,
            spawnCommand,
            buildWindows,
            resolveIdentity,
            log: () => undefined,
            errorLog: () => undefined,
        });
        expect(installResult.status).toBe(0);
        expect(existsSync(legacyInstaller)).toBe(true);
        expect(existsSync(join(outputDir, "skillport_2.0.0_windows_x64_nsis.exe"))).toBe(true);
        expect(spawned).toEqual([
            {
                command: "cargo",
                args: ["build", "-p", "skillport-desktop", "--bin", "skillport", "--release", "--locked"],
            },
            {
                command: "cargo",
                args: ["build", "-p", "skillport-cli", "--bin", "skillport-cli", "--release", "--locked"],
            },
            {
                command: join(outputDir, "skillport_2.0.0_windows_x64_nsis.exe"),
                args: ["/P"],
            },
        ]);
        spawned.length = 0;
        const skipBuildResult = gpui.runGpuiInstall({ only: ["nsis"], smoke: false, skipBuild: true }, {
            platform: "win32",
            repoRoot: repo,
            outputDir,
            spawnCommand,
            buildWindows,
            resolveIdentity,
            log: () => undefined,
            errorLog: () => undefined,
        });
        expect(skipBuildResult.status).toBe(0);
        expect(spawned).toEqual([
            {
                command: join(outputDir, "skillport_2.0.0_windows_x64_nsis.exe"),
                args: ["/P"],
            },
        ]);
    });
    it("delegates gpui-install to build on macOS and rejects Linux without building", () => {
        const repo = createTempRepo("2.0.0");
        const outputDir = join(repo, "outputs");
        const stagedDmg = join(repo, "skillport_2.0.0_macos_universal.dmg");
        writeFileSync(stagedDmg, "dmg");
        const macSpawn = createFn(() => 0);
        const macResult = gpui.runGpuiInstall({ only: ["nsis"] }, {
            platform: "darwin",
            repoRoot: repo,
            outputDir,
            spawnCommand: macSpawn,
            planUnix: createFn(() => ({ platform: "macos" })),
            buildUnix: createFn(() => [stagedDmg]),
            log: () => undefined,
            errorLog: () => undefined,
        });
        expect(macResult.status).toBe(0);
        expect(macResult.delegatedToBuild).toBe(true);
        expect(macSpawn).toHaveBeenCalledTimes(4);
        expect(existsSync(join(outputDir, "skillport_2.0.0_macos_universal.dmg"))).toBe(true);
        const linuxSpawn = createFn(() => 0);
        const linuxErrors = [];
        const linuxResult = gpui.runGpuiInstall({ only: ["nsis"] }, {
            platform: "linux",
            repoRoot: repo,
            outputDir,
            spawnCommand: linuxSpawn,
            log: () => undefined,
            errorLog: (message) => linuxErrors.push(message),
        });
        expect(linuxResult.status).toBe(1);
        expect(linuxSpawn).not.toHaveBeenCalled();
        expect(linuxErrors.join("\n")).toContain("only supported on Windows NSIS builds");
    });
});
