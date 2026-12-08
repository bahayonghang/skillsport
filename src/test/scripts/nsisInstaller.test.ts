/// <reference types="node" />

import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

type TemplateHelpers = {
  escapeNsis: (value: string) => string;
  renderNsisTemplate: (template: string, data: Record<string, unknown>) => string;
};

type SkeletonConfig = {
  productName: string;
  identifier: string;
  publisher?: string;
  mainBinaryName: string;
  [key: string]: unknown;
};

type InstallerHelpers = {
  assertSkeletonIdentity: (config: SkeletonConfig) => void;
  buildTemplateData: (input: {
    config: SkeletonConfig;
    version: string;
    mainBinaryPath: string;
    licensePath?: string;
    installerIconPath?: string;
    pluginsPath: string;
    languageFiles: string[];
    estimatedSizeKb: number;
  }) => Record<string, unknown>;
  versionWithBuild: (version: string) => string;
  DEFAULT_CONFIG: string;
  TEMPLATE_DIR: string;
};

// @ts-expect-error The NSIS template renderer is an ESM Node script outside the TS source tree.
const templateModule = await import("../../../scripts/release/nsis-template.mjs");
// @ts-expect-error The NSIS installer builder is an ESM Node script outside the TS source tree.
const installerModule = await import("../../../scripts/release/build-nsis-installer.mjs");
const { escapeNsis, renderNsisTemplate } = templateModule as TemplateHelpers;
const { assertSkeletonIdentity, buildTemplateData, versionWithBuild, DEFAULT_CONFIG, TEMPLATE_DIR } =
  installerModule as InstallerHelpers;

const template = fs.readFileSync(path.join(TEMPLATE_DIR, "installer.nsi"), "utf8");
const skeleton = JSON.parse(fs.readFileSync(DEFAULT_CONFIG, "utf8")) as SkeletonConfig;

function skeletonData() {
  return buildTemplateData({
    config: skeleton,
    version: "2.0.0",
    mainBinaryPath: "C:\\stage\\skillport.exe",
    licensePath: "C:\\stage\\license_file",
    pluginsPath: "C:\\tauri\\plugins\\x86-unicode",
    languageFiles: ["C:\\stage\\English.nsh"],
    estimatedSizeKb: 25590,
  });
}

describe("NSIS template renderer", () => {
  it("escapes values with tauri-bundler's NSIS escape function", () => {
    expect(escapeNsis('a"b$c`d\ne\tf\rg')).toBe('a$\\"b$$c$\\`d$\\ne$\\tf$\\rg');
  });

  // Expected output is what handlebars-rs 6.4.4 with tauri's helpers renders
  // for the same input (`#each` moves the context to the item, so `raw` is
  // empty inside it).
  it("renders paths, helpers, blocks, block params and standalone lines", () => {
    const rendered = renderNsisTemplate(
      [
        "A {{name}}",
        "{{#if flag}}",
        "  yes",
        "{{else}}",
        "  no",
        "{{/if}}",
        "{{#each items as |item| ~}}",
        '  [{{item}}|{{or item.missing item}}|{{no-escape raw}}]',
        "{{/each}}",
        "{{#each map}}",
        "  {{no-escape @key}}={{this.[1]}} dir\\\\{{this.[0]}}",
        "{{/each}}",
        "",
      ].join("\n"),
      {
        name: 'x"$',
        flag: false,
        items: ["p", "q"],
        raw: "$keep",
        map: { "z.txt": ["d", "Z"], "a.txt": ["e", "A"] },
      },
    );
    expect(rendered).toBe(
      [
        'A x$\\"$$',
        "  no",
        "[p|p|]",
        "[q|q|]",
        "  a.txt=A dir\\e",
        "  z.txt=Z dir\\d",
        "",
      ].join("\n"),
    );
  });

  it("throws on Handlebars features the vendored template does not use", () => {
    expect(() => renderNsisTemplate("{{#unless x}}y{{/unless}}", {})).toThrow(/Unsupported block/);
    expect(() => renderNsisTemplate("{{> partial}}", {})).toThrow(/Unsupported tag/);
    expect(() => renderNsisTemplate("{{{raw}}}", {})).toThrow(/Unsupported tag/);
    expect(() => renderNsisTemplate("{{lookup a b}}", {})).toThrow(/Unknown helper/);
    expect(() => renderNsisTemplate("{{#if a}}x", {})).toThrow(/Unclosed/);
    expect(() => renderNsisTemplate("{{list}}", { list: [1] })).toThrow(/list/);
  });
});

describe("skeleton NSIS installer", () => {
  it("renders the vendored template completely with the skeleton identity", () => {
    const rendered = renderNsisTemplate(template, skeletonData());
    expect(rendered).not.toMatch(/\{\{|\}\}/);
    expect(rendered).toContain('!define PRODUCTNAME "SkillPort Skeleton"');
    expect(rendered).toContain('!define BUNDLEID "com.bahayonghang.skillport.skeleton"');
    expect(rendered).toContain('!define MAINBINARYNAME "skillport"');
    expect(rendered).toContain('!define INSTALLMODE "currentUser"');
    expect(rendered).toContain('!define VERSIONWITHBUILD "2.0.0.0"');
    // GPUI does not need WebView2: the WebView2 section compiles out.
    expect(rendered).toContain('!define INSTALLWEBVIEW2MODE ""');
    expect(rendered).toContain('!addplugindir "C:\\tauri\\plugins\\x86-unicode"');
    expect(rendered).toContain('!include "C:\\stage\\English.nsh"');
  });

  it("refuses the real SkillPort identity, which only W3-01 packages", () => {
    expect(() => assertSkeletonIdentity({ ...skeleton, productName: "SkillPort" })).toThrow(/W3-01/);
    expect(() =>
      assertSkeletonIdentity({ ...skeleton, identifier: "com.bahayonghang.skillport" }),
    ).toThrow(/W3-01/);
    expect(() => assertSkeletonIdentity(skeleton)).not.toThrow();
  });

  it("derives VIProductVersion like tauri-bundler", () => {
    expect(versionWithBuild("2.0.0")).toBe("2.0.0.0");
    expect(versionWithBuild("2.0.0+17")).toBe("2.0.0.17");
    expect(versionWithBuild("2.0.0-rc.1+abc")).toBe("2.0.0.0");
    expect(() => versionWithBuild("2.0")).toThrow(/invalid app version/);
  });
});
