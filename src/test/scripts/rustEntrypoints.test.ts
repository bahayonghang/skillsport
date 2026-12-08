/// <reference types="node" />

import { describe, expect, it } from "vitest";

type Metadata = {
  packages: {
    id: string;
    name: string;
    default_run?: string | null;
    targets: { name: string; kind: string[]; "required-features"?: string[] }[];
    dependencies?: { name: string; req: string }[];
  }[];
  resolve: { nodes: { id: string; deps: { pkg: string }[] }[] } | null;
};

type EntrypointHelpers = {
  findForbiddenDependencies: (
    metadata: Metadata,
    rootNames: string[],
    forbiddenPrefixes: string[],
  ) => string[];
  checkRustEntrypoints: (args: {
    metadata: Metadata;
    tauriConfig: { build?: { features?: string[] } };
  }) => string[];
  checkDesktopPackage: (metadata: Metadata) => string[];
};

// @ts-expect-error The entrypoint checker is an ESM Node script outside the TS source tree.
const { findForbiddenDependencies, checkRustEntrypoints, checkDesktopPackage } = (await import("../../../scripts/check/check-rust-entrypoints.mjs")) as EntrypointHelpers;

const pkg = (
  name: string,
  targets: Metadata["packages"][number]["targets"] = [],
  defaultRun: string | null = null,
) => ({ id: `${name}-id`, name, default_run: defaultRun, targets });
const bin = (name: string, requiredFeatures?: string[]) => ({
  name,
  kind: ["bin"],
  ...(requiredFeatures ? { "required-features": requiredFeatures } : {}),
});
const node = (name: string, deps: string[]) => ({
  id: `${name}-id`,
  deps: deps.map((dep) => ({ pkg: `${dep}-id` })),
});

function workspace(coreDeps: string[] = ["serde"]): Metadata {
  return {
    packages: [
      pkg(
        "skillport",
        [
          { name: "skillport_lib", kind: ["lib"] },
          bin("skillport"),
          bin("skillport-cli", ["bundle-cli"]),
          bin("release-signature-verifier"),
        ],
        "skillport",
      ),
      pkg("skillport-cli", [{ name: "skillport_cli", kind: ["lib"] }, bin("skillport-cli")]),
      pkg("skillport-core", [{ name: "skillport_core", kind: ["lib"] }]),
      pkg("serde"),
      pkg("tauri"),
      pkg("tauri-utils"),
      pkg("gpui"),
    ],
    resolve: {
      nodes: [
        node("skillport", ["skillport-core", "skillport-cli", "tauri"]),
        node("skillport-cli", ["skillport-core", "serde"]),
        node("skillport-core", coreDeps),
        node("serde", []),
        node("tauri", ["tauri-utils"]),
        node("tauri-utils", []),
        node("gpui", []),
      ],
    },
  };
}

const bundledCli = { build: { features: ["bundle-cli"] } };

describe("rust entrypoint and crate boundary gate", () => {
  it("finds tauri and gpui packages reachable from the given roots, including transitively", () => {
    expect(findForbiddenDependencies(workspace(), ["skillport-core", "skillport-cli"], ["tauri", "gpui"])).toEqual([]);
    expect(
      findForbiddenDependencies(workspace(["serde", "tauri"]), ["skillport-core"], ["tauri", "gpui"]),
    ).toEqual(["skillport-core -> tauri", "skillport-core -> tauri-utils"]);
    expect(
      findForbiddenDependencies(workspace(["gpui"]), ["skillport-cli"], ["tauri", "gpui"]),
    ).toEqual(["skillport-cli -> gpui"]);
  });

  it("accepts the workspace layout with the feature-gated bundled CLI", () => {
    expect(checkRustEntrypoints({ metadata: workspace(), tauriConfig: bundledCli })).toEqual([]);
  });

  it("requires the desktop bundle to build its CLI shim", () => {
    expect(checkRustEntrypoints({ metadata: workspace(), tauriConfig: { build: {} } })).toEqual([
      "tauri.conf.json build.features must include bundle-cli so installers ship skillport-cli.",
    ]);

    const ungated = workspace();
    ungated.packages[0].targets[2] = bin("skillport-cli");
    expect(checkRustEntrypoints({ metadata: ungated, tauriConfig: bundledCli })).toEqual([
      "The skillport package's skillport-cli bin must require the bundle-cli feature.",
    ]);
  });

  it("rejects a core that reaches tauri", () => {
    expect(
      checkRustEntrypoints({ metadata: workspace(["tauri"]), tauriConfig: bundledCli }),
    ).toEqual([
      "skillport-core and skillport-cli must not depend on tauri*/gpui* crates: "
        + "skillport-core -> tauri, skillport-core -> tauri-utils, "
        + "skillport-cli -> tauri, skillport-cli -> tauri-utils.",
    ]);
  });

  it("keeps the desktop entrypoint and bin set explicit", () => {
    const extraBin = workspace();
    extraBin.packages[0].targets.push(bin("debug-tool"));
    expect(checkRustEntrypoints({ metadata: extraBin, tauriConfig: bundledCli })).toEqual([
      "Unexpected binary target(s) would be included in desktop bundles: debug-tool.",
    ]);

    const noCliPackage = workspace();
    noCliPackage.packages = noCliPackage.packages.filter((entry) => entry.name !== "skillport-cli");
    expect(checkRustEntrypoints({ metadata: noCliPackage, tauriConfig: bundledCli })).toContain(
      "Cargo package 'skillport-cli' must provide the skillport-cli bin.",
    );
  });

  it("keeps the GPUI desktop bin distinct and its gpui* pins exact", () => {
    const desktop = (bins: string[], deps: { name: string; req: string }[]) => {
      const metadata = workspace();
      metadata.packages.push({
        ...pkg("skillport-desktop", [
          { name: "skillport_desktop", kind: ["lib"] },
          ...bins.map((name) => bin(name)),
        ]),
        dependencies: deps,
      });
      return metadata;
    };
    const pinned = [
      { name: "gpui-pre", req: "=0.3.16" },
      { name: "gpui-kit", req: "=0.13.0" },
      { name: "tokio", req: "^1" },
    ];
    expect(checkDesktopPackage(workspace())).toEqual([]);
    expect(checkDesktopPackage(desktop(["skillport-desktop"], pinned))).toEqual([]);
    expect(
      checkRustEntrypoints({ metadata: desktop(["skillport-desktop"], pinned), tauriConfig: bundledCli }),
    ).toEqual([]);
    expect(checkDesktopPackage(desktop(["skillport"], pinned))).toEqual([
      "Cargo package 'skillport-desktop' must provide exactly the skillport-desktop bin until W3-08, got: skillport.",
    ]);
    expect(
      checkDesktopPackage(desktop(["skillport-desktop"], [{ name: "gpui-component", req: "^0.13.0" }])),
    ).toEqual([
      "gpui* dependencies of skillport-desktop must be exact (=x.y.z) pins: gpui-component ^0.13.0.",
    ]);
  });
});
