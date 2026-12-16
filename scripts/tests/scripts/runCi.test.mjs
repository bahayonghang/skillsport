import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "../lib/test-helpers.mjs";
const runCiHelpers = (await import("../../check/run-ci.mjs"));
const { CI_LANES, parseCiArgs, runCi, selectWindowsCommandCandidate, spawnStep, } = runCiHelpers;
const tempDirs = [];
afterEach(() => {
    for (const tempDir of tempDirs.splice(0)) {
        rmSync(tempDir, { recursive: true, force: true });
    }
});
describe("CI command lanes", () => {
    it("uses where.exe candidate order instead of preferring a later command shim", () => {
        expect(selectWindowsCommandCandidate([
            "C:\\tools\\pnpm.exe",
            "C:\\fallback\\pnpm.cmd",
        ], "pnpm")).toBe("C:\\tools\\pnpm.exe");
        expect(selectWindowsCommandCandidate(["C:\\tools\\pnpm.cmd"], "pnpm")).toBe("C:\\tools\\pnpm.cmd");
        expect(selectWindowsCommandCandidate([], "pnpm")).toBe("pnpm");
    });
    it("generates and checks only the shared schema", () => {
        const { scripts } = JSON.parse(readFileSync("package.json", "utf8"));
        expect(scripts["docs:gen"]).toBe("node scripts/docs/build-schema-table.mjs");
        expect(scripts["docs:gen:check"]).toBe("node scripts/docs/build-schema-table.mjs --check");
        expect(scripts["docs:ipc"]).toBeUndefined();
        expect(scripts["docs:ipc:check"]).toBeUndefined();
        expect(CI_LANES.quick[1].args).toEqual(["docs:gen:check"]);
    });
    it("keeps quick, common, and platform ownership explicit", () => {
        const packageJson = JSON.parse(readFileSync("package.json", "utf8"));
        expect(CI_LANES.quick[0]).toEqual({
            name: "version",
            command: "pnpm",
            args: ["version:check"],
        });
        expect(CI_LANES.quick.map((step) => step.name)).toEqual([
            "version",
            "docs-generated",
            "size",
            "entrypoints",
            "fmt",
        ]);
        expect(CI_LANES.common.map((step) => step.name)).toEqual([
            ...CI_LANES.quick.map((step) => step.name),
            "test",
            "docs",
        ]);
        expect(CI_LANES.common[CI_LANES.common.length - 1]).toEqual({
            name: "docs",
            command: "pnpm",
            args: ["docs:site:build"],
        });
        expect(packageJson.scripts["docs:site:build"]).toBe("vitepress build docs");
        expect(packageJson.scripts["docs:build"]).toBe("pnpm docs:gen:check && pnpm docs:site:build");
        expect(CI_LANES["rust-platform"].map((step) => step.name)).toEqual([
            "clippy",
            "test",
        ]);
    });
    it("runs every Rust gate across the whole Cargo workspace from the root manifest", () => {
        const cargoSteps = [...CI_LANES.quick, ...CI_LANES["rust-platform"]].filter((step) => step.command === "cargo");
        expect(cargoSteps.map((step) => step.args)).toEqual([
            ["fmt", "--all", "--", "--check"],
            ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
            ["test", "--workspace", "--locked"],
        ]);
    });
    it("selects one lane or the default all lanes", async () => {
        const calls = [];
        const executeStep = async ({ lane, step }) => {
            calls.push(`${lane}:${step.name}`);
        };
        await runCi({ lane: "quick", executeStep, summaryPath: null });
        expect(calls).toEqual(CI_LANES.quick.map((step) => `quick:${step.name}`));
        calls.length = 0;
        await runCi({ executeStep, summaryPath: null });
        expect(calls).toEqual(expect.arrayContaining([
            ...CI_LANES.common.map((step) => `common:${step.name}`),
            ...CI_LANES["rust-platform"].map((step) => `rust-platform:${step.name}`),
        ]));
        expect(calls).toHaveLength(CI_LANES.common.length + CI_LANES["rust-platform"].length);
        calls.length = 0;
        await runCi({ lane: "all", executeStep, summaryPath: null });
        expect(calls).toEqual(expect.arrayContaining([
            ...CI_LANES.common.map((step) => `common:${step.name}`),
            ...CI_LANES["rust-platform"].map((step) => `rust-platform:${step.name}`),
        ]));
        expect(calls).toHaveLength(CI_LANES.common.length + CI_LANES["rust-platform"].length);
    });
    it("rejects unknown or malformed lane arguments", async () => {
        expect(parseCiArgs([])).toEqual({ lane: "all" });
        expect(parseCiArgs(["--lane", "common"])).toEqual({ lane: "common" });
        expect(parseCiArgs(["--lane", "all"])).toEqual({ lane: "all" });
        expect(() => parseCiArgs(["--lane", "missing"])).toThrowError(/Unknown CI lane: missing/);
        expect(() => parseCiArgs(["common"])).toThrowError(/Usage:/);
        await expect(runCi({ lane: "missing", summaryPath: null })).rejects.toThrowError(/Unknown CI lane: missing/);
        const cli = spawnSync(process.execPath, ["scripts/check/run-ci.mjs", "--lane", "missing"], { cwd: process.cwd(), encoding: "utf8" });
        expect(cli.status).toBe(1);
        expect(cli.stderr).toContain("Unknown CI lane: missing");
    });
    it("stops a lane after its first failed step", async () => {
        const calls = [];
        const executeStep = async ({ step }) => {
            calls.push(step.name);
            if (step.name === "size")
                throw new Error("size failed");
        };
        await expect(runCi({ lane: "common", executeStep, summaryPath: null })).rejects.toThrowError("size failed");
        expect(calls).toEqual(["version", "docs-generated", "size"]);
    });
    it("fails rust-platform when cargo test fails and skips no later step", async () => {
        const calls = [];
        const executeStep = async ({ step }) => {
            calls.push(step.name);
            if (step.name === "test")
                throw new Error("cargo test failed");
        };
        await expect(runCi({ lane: "rust-platform", executeStep, summaryPath: null })).rejects.toThrowError("cargo test failed");
        expect(calls).toEqual(["clippy", "test"]);
    });
    it("does not run cargo test after an earlier rust-platform failure", async () => {
        const calls = [];
        const executeStep = async ({ step }) => {
            calls.push(step.name);
            if (step.name === "clippy")
                throw new Error("clippy failed");
        };
        await expect(runCi({ lane: "rust-platform", executeStep, summaryPath: null })).rejects.toThrowError("clippy failed");
        expect(calls).toEqual(["clippy"]);
    });
    it("aborts a running sibling lane after the first failure", async () => {
        let startPlatform;
        const platformStarted = new Promise((resolve) => {
            startPlatform = resolve;
        });
        let platformAborted = false;
        const executeStep = async ({ lane, signal }) => {
            if (lane === "common") {
                await platformStarted;
                throw new Error("common failed");
            }
            startPlatform();
            await new Promise((_resolve, reject) => {
                signal.addEventListener("abort", () => {
                    platformAborted = true;
                    reject(new Error("platform aborted"));
                }, { once: true });
            });
        };
        await expect(runCi({ executeStep, summaryPath: null })).rejects.toThrowError("common failed");
        expect(platformAborted).toBe(true);
    });
    it("terminates the spawned command tree after cancellation", async () => {
        const grandchildScript = "setInterval(() => undefined, 1000);";
        const parentScript = [
            "const { spawn } = require('node:child_process');",
            `const child = spawn(process.execPath, ['-e', ${JSON.stringify(grandchildScript)}], { stdio: 'ignore' });`,
            "console.log(`ready:${child.pid}`);",
            "setInterval(() => undefined, 1000);",
        ].join("");
        const controller = new AbortController();
        let markReady;
        const ready = new Promise((resolve) => {
            markReady = resolve;
        });
        const execution = spawnStep({
            lane: "test",
            step: { name: "process-tree", command: process.execPath, args: ["-e", parentScript] },
            signal: controller.signal,
            writeLine: (message) => {
                const match = message.match(/ready:(\d+)/);
                if (match)
                    markReady(Number(match[1]));
            },
            writeError: () => undefined,
        });
        const grandchildPid = await ready;
        controller.abort(new Error("test cancellation"));
        await expect(execution).rejects.toThrowError(/stopped after sibling failure/);
        const processExists = () => {
            try {
                process.kill(grandchildPid, 0);
                return true;
            }
            catch (error) {
                if (error.code === "ESRCH")
                    return false;
                throw error;
            }
        };
        const deadline = Date.now() + 2_000;
        while (processExists() && Date.now() < deadline) {
            await new Promise((resolve) => setTimeout(resolve, 50));
        }
        expect(processExists()).toBe(false);
    });
    it("writes deterministic step timing and lane results to the job summary", async () => {
        const rootDir = mkdtempSync(join(tmpdir(), "skillport-ci-summary-"));
        tempDirs.push(rootDir);
        const summaryPath = join(rootDir, "summary.md");
        let clock = 0;
        const now = () => {
            clock += 1_000;
            return clock;
        };
        await runCi({
            lane: "rust-platform",
            executeStep: async () => undefined,
            now,
            summaryPath,
            writeLine: () => undefined,
            writeError: () => undefined,
        });
        const summary = readFileSync(summaryPath, "utf8");
        expect(summary).toContain("## CI lane summary");
        expect(summary).toContain("| rust-platform | clippy | success | 1.0 |");
        expect(summary).toContain("| rust-platform | test | success | 1.0 |");
        expect(summary).not.toContain("trellis-python");
        expect(summary).toContain("| rust-platform | success |");
    });
});
