import { describe, expect, it } from "../lib/test-helpers.mjs";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
const releaseContextModule = await import("../../release/release-context.mjs");
const { parseReleaseTag, resolveReleaseTag, resolveRehearsalRef, resolveRehearsalContext, resolveReleaseContext, validateVersionSet, cargoWorkspaceVersion, readCargoWorkspaceVersion, run, RESOLVER_SUBPROCESS_TIMEOUT_MS, RESOLVER_OUTPUT_CAP_BYTES, } = releaseContextModule;
describe("release context", () => {
    it("resolves publish and rehearsal contexts for the GPUI workspace", () => {
        const cwd = mkdtempSync(join(tmpdir(), "skillport-context-"));
        const sha = "a".repeat(40);
        const members = ["skillport-desktop", "skillport-cli", "skillport-core"];
        const exec = (command) => command === "git" ? sha : JSON.stringify({
            packages: members.map((name) => ({ name, id: name, version: "2.0.0" })),
            workspace_members: members,
        });
        const publish = () => resolveReleaseContext({ tag: "v2.0.0", cwd, exec });
        const rehearse = () => resolveRehearsalContext({ sha, cwd, exec });
        try {
            writeFileSync(join(cwd, "package.json"), '{"version":"2.0.0"}');
            expect(publish().version).toBe("2.0.0");
            expect(rehearse().version).toBe("2.0.0");
            members.shift();
            expect(rehearse).toThrow(/skillport-desktop/);
            members[0] = "skillport-desktop";
            expect(rehearse).toThrow(/skillport-cli/);
        }
        finally {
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
        expect(() => validateVersionSet({
            tag: "v2.0.0",
            packageVersion: "2.0.0",
            cargoVersion: "2.0.1",
        })).toThrow(/Cargo workspace \(Cargo\.toml\/Cargo\.lock\) version mismatch/);
        expect(() => validateVersionSet({
            tag: "v2.0.0",
            packageVersion: "2.0.1",
            cargoVersion: "2.0.0",
        })).toThrow(/package\.json version mismatch/);
    });
    it("reads one Cargo version from every workspace member", () => {
        const member = (name, version) => ({ id: `${name}-id`, name, version });
        const metadata = (coreVersion) => ({
            packages: [
                member("skillport-desktop", "2.0.0"),
                member("skillport-cli", "2.0.0"),
                member("skillport-core", coreVersion),
                member("serde", "1.0.0"),
            ],
            workspace_members: ["skillport-desktop-id", "skillport-cli-id", "skillport-core-id"],
        });
        expect(cargoWorkspaceVersion(metadata("2.0.0"))).toBe("2.0.0");
        expect(() => cargoWorkspaceVersion(metadata("2.0.1"))).toThrow(/Cargo workspace members disagree on version: skillport-desktop@2\.0\.0, skillport-cli@2\.0\.0, skillport-core@2\.0\.1/);
        expect(() => cargoWorkspaceVersion({ ...metadata("2.0.0"), workspace_members: ["skillport-core-id"] })).toThrow(/does not contain the skillport-desktop package/);
    });
    it("queries locked metadata from the workspace root manifest", () => {
        const calls = [];
        const version = readCargoWorkspaceVersion({
            cwd: "repo",
            exec: (_command, args) => {
                calls.push(args);
                return JSON.stringify({
                    packages: [
                        { id: "skillport-desktop-id", name: "skillport-desktop", version: "2.0.0" },
                        { id: "skillport-cli-id", name: "skillport-cli", version: "2.0.0" },
                    ],
                    workspace_members: ["skillport-desktop-id", "skillport-cli-id"],
                });
            },
        });
        expect(version).toBe("2.0.0");
        expect(calls).toEqual([
            ["metadata", "--manifest-path", "Cargo.toml", "--locked", "--no-deps", "--format-version", "1"],
        ]);
    });
    it("uses a peeled tag commit, origin/main ancestry, and locked Cargo metadata", () => {
        const calls = [];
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
        expect(() => run(process.execPath, ["-e", "setTimeout(() => {}, 60_000)"], process.cwd(), { timeoutMs: 400 })).toThrow(/release-context: .+ timed out after 400ms\./);
        expect(Date.now() - started).toBeLessThan(10_000);
    }, 15_000);
    it("maps oversized resolver output to a staged error", () => {
        expect(() => run(process.execPath, ["-e", "process.stdout.write('x'.repeat(65536))"], process.cwd(), { maxBuffer: 1024 })).toThrow(/release-context: .+ output exceeded 1024 bytes\./);
    });
});
