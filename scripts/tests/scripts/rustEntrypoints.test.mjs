import { describe, expect, it } from "../lib/test-helpers.mjs";
const { findForbiddenDependencies, checkRustEntrypoints, checkDesktopPackage } = (await import("../../check/check-rust-entrypoints.mjs"));
const pkg = (name, targets = [], dependencies = []) => ({
    id: `${name}-id`,
    name,
    targets,
    dependencies,
});
const bin = (name) => ({ name, kind: ["bin"] });
const node = (name, deps) => ({
    id: `${name}-id`,
    deps: deps.map((dep) => ({ pkg: `${dep}-id` })),
});
const pinnedGpuiDeps = [
    { name: "gpui-pre", req: "=0.3.16" },
    { name: "gpui-kit", req: "=0.13.0" },
    { name: "tokio", req: "^1" },
];
function workspace(coreDeps = ["serde"], desktopBins = ["skillport"], desktopDeps = pinnedGpuiDeps) {
    return {
        packages: [
            pkg("skillport-desktop", [{ name: "skillport_desktop", kind: ["lib"] }, ...desktopBins.map((name) => bin(name))], desktopDeps),
            pkg("skillport-cli", [{ name: "skillport_cli", kind: ["lib"] }, bin("skillport-cli")]),
            pkg("skillport-release-verifier", [bin("skillport-release-verifier")]),
            pkg("skillport-core", [{ name: "skillport_core", kind: ["lib"] }]),
            pkg("serde"),
            pkg("tauri"),
            pkg("tauri-utils"),
            pkg("gpui"),
        ],
        resolve: {
            nodes: [
                node("skillport-desktop", ["skillport-core", "gpui"]),
                node("skillport-cli", ["skillport-core", "serde"]),
                node("skillport-release-verifier", ["serde"]),
                node("skillport-core", coreDeps),
                node("serde", []),
                node("tauri", ["tauri-utils"]),
                node("tauri-utils", []),
                node("gpui", []),
            ],
        },
    };
}
describe("rust entrypoint and crate boundary gate", () => {
    it("finds tauri and gpui packages reachable from the given roots, including transitively", () => {
        expect(findForbiddenDependencies(workspace(), ["skillport-core", "skillport-cli"], ["tauri", "gpui"])).toEqual([]);
        expect(findForbiddenDependencies(workspace(["serde", "tauri"]), ["skillport-core"], ["tauri", "gpui"])).toEqual(["skillport-core -> tauri", "skillport-core -> tauri-utils"]);
        expect(findForbiddenDependencies(workspace(["gpui"]), ["skillport-cli"], ["tauri", "gpui"])).toEqual(["skillport-cli -> gpui"]);
    });
    it("accepts the post-cutover GPUI workspace layout", () => {
        expect(checkRustEntrypoints({ metadata: workspace() })).toEqual([]);
    });
    it("rejects a core that reaches tauri or gpui", () => {
        expect(checkRustEntrypoints({ metadata: workspace(["tauri"]) })).toEqual([
            "skillport-core and skillport-cli must not depend on tauri*/gpui* crates: "
                + "skillport-core -> tauri, skillport-core -> tauri-utils, "
                + "skillport-cli -> tauri, skillport-cli -> tauri-utils.",
        ]);
    });
    it("keeps the workspace binary targets explicit", () => {
        const extraBin = workspace(["serde"], ["skillport", "debug-tool"]);
        expect(checkRustEntrypoints({ metadata: extraBin })).toEqual([
            "Cargo package 'skillport-desktop' must provide exactly the skillport bin, got: skillport, debug-tool.",
        ]);
        const noCliPackage = workspace();
        noCliPackage.packages = noCliPackage.packages.filter((entry) => entry.name !== "skillport-cli");
        expect(checkRustEntrypoints({ metadata: noCliPackage })).toContain("Cargo package 'skillport-cli' must provide the skillport-cli bin.");
        const noVerifier = workspace();
        noVerifier.packages = noVerifier.packages.filter((entry) => entry.name !== "skillport-release-verifier");
        expect(checkRustEntrypoints({ metadata: noVerifier })).toContain("Cargo package 'skillport-release-verifier' must provide the skillport-release-verifier bin.");
    });
    it("keeps the GPUI desktop bin named skillport and its gpui* pins exact", () => {
        expect(checkDesktopPackage(workspace())).toEqual([]);
        expect(checkDesktopPackage(workspace(["serde"], ["skillport-desktop"], pinnedGpuiDeps))).toEqual([
            "Cargo package 'skillport-desktop' must provide exactly the skillport bin, got: skillport-desktop.",
        ]);
        expect(checkDesktopPackage(workspace(["serde"], ["skillport"], [{ name: "gpui-component", req: "^0.13.0" }]))).toEqual([
            "gpui* dependencies of skillport-desktop must be exact (=x.y.z) pins: gpui-component ^0.13.0.",
        ]);
    });
});
