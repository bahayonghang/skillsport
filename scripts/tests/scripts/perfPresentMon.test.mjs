// PresentMon CSV analysis for the perf baseline (W0-07, spec §8). The CSVs are
// synthetic, hand-written from PresentMon's documented column lists.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "../lib/test-helpers.mjs";
const repoRoot = path.resolve(import.meta.dirname, "../../..");
const modulePath = path.join(repoRoot, "scripts/perf/PresentMonParse.psm1");
const scriptPath = path.join(repoRoot, "scripts/perf/measure-presentmon.ps1");
const fixtures = path.join(repoRoot, "scripts/tests/fixtures/presentmon");
const v1 = path.join(fixtures, "synthetic-v1-idle.csv");
const v2 = path.join(fixtures, "synthetic-v2-idle.csv");
function powershell() {
    const pwsh = spawnSync("pwsh", ["-NoProfile", "-Command", "exit 0"], { encoding: "utf8" });
    return pwsh.status === 0 ? "pwsh" : "powershell.exe";
}
const shell = process.platform === "win32" ? powershell() : "pwsh";
function ps(command) {
    const result = spawnSync(shell, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", `Import-Module '${modulePath}' -Force; ${command}`], { encoding: "utf8" });
    if (result.status !== 0) {
        throw new Error(`powershell failed (${result.status}): ${result.stderr}`);
    }
    return JSON.parse(result.stdout);
}
function idle(csv, pids) {
    const ids = pids.length ? `-ProcessIds ${pids.join(",")}` : "";
    return ps(`$c = Import-PresentMonCsv -Path '${csv}' ${ids}; ` +
        `[pscustomobject]@{ presents = (Measure-IdlePresents -Capture $c); ` +
        `intervals = (Measure-PresentIntervals -Capture $c); first = (Get-FirstPresentQpc -Capture $c) } | ConvertTo-Json -Depth 4`);
}
describe.skipIf(process.platform !== "win32")("PresentMon CSV analysis", { timeout: 30_000 }, () => {
    it("bounds idle presents by max(displayed_v1, dxgi_present) for the target process", () => {
        const result = idle(v1, [4242]);
        expect(result.presents).toEqual({
            format: "v1",
            presents: 3,
            displayed_v1: 1,
            dxgi_present: 3,
            idle_frames_upper: 3,
        });
        expect(result.intervals).toEqual({ samples: 3, p50_ms: 33.4, p95_ms: 500, max_ms: 500 });
        expect(result.first).toBe(1000200);
    });
    it("takes the displayed count when a child process presents through another runtime", () => {
        const result = idle(v1, [4242, 4243]);
        expect(result.presents.displayed_v1).toBe(4);
        expect(result.presents.dxgi_present).toBe(3);
        expect(result.presents.idle_frames_upper).toBe(4);
        expect(result.first).toBe(1000100);
    });
    it("keeps every row without a process filter", () => {
        expect(idle(v1, []).presents.presents).toBe(7);
    });
    it("reads the PresentMon 2.x default columns (DisplayedTime NA = not displayed)", () => {
        const result = idle(v2, [4242]);
        expect(result.presents).toEqual({
            format: "v2",
            presents: 2,
            displayed_v1: 1,
            dxgi_present: 2,
            idle_frames_upper: 2,
        });
        expect(result.intervals.p95_ms).toBe(500);
        expect(result.first).toBeNull();
    });
    it("reads the 2.6 console MsUntilDisplayed column and filters by process", () => {
        const result = idle(path.join(fixtures, "synthetic-v26-idle.csv"), [4242]);
        expect(result.presents.displayed_v1).toBe(1);
        expect(result.presents.dxgi_present).toBe(1);
        expect(result.intervals.p95_ms).toBe(95);
    });
    it("converts a QPC first present to milliseconds after process creation", () => {
        expect(ps("ConvertTo-StartupMs -FirstPresentQpc 1000100 -CreationQpc 1000000 -Frequency 10000")).toBe(10);
    });
    it("analyses an existing capture through the driver without PresentMon", () => {
        const outDir = fs.mkdtempSync(path.join(os.tmpdir(), "perf-idle-"));
        const result = spawnSync(shell, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", scriptPath, "-Mode", "idle", "-InputCsv", v1,
            "-ProcessId", "4242", "-OutDir", outDir], { encoding: "utf8" });
        expect(result.status, result.stderr).toBe(0);
        expect(JSON.parse(result.stdout).presents.idle_frames_upper).toBe(3);
        expect(fs.readdirSync(outDir).some((name) => name.startsWith("presentmon-idle-"))).toBe(true);
        fs.rmSync(outDir, { recursive: true, force: true });
    });
    it("prints install instructions and exits non-zero when PresentMon is missing", () => {
        const result = spawnSync(shell, ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", scriptPath, "-Mode", "idle", "-ProcessId",
            String(process.pid), "-PresentMonPath", path.join(os.tmpdir(), "no-such-dir", "PresentMon.exe")], { encoding: "utf8", env: { ...process.env, PRESENTMON_PATH: "" } });
        expect(result.status).toBe(3);
        expect(result.stderr).toContain("PresentMon was not found");
        expect(result.stderr).toContain("github.com/GameTechDev/PresentMon/releases");
    });
});
