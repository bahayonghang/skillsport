/// <reference types="node" />

import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

type Identity = Record<string, unknown> & {
  productName: string;
  identifier: string;
  deepLinkSchemes: string[];
};

type TemplateHelpers = {
  escapeNsis: (value: string) => string;
  renderNsisTemplate: (template: string, data: Record<string, unknown>) => string;
  renderWixTemplate: (template: string, data: Record<string, unknown>) => string;
};

type NsisHelpers = {
  buildNsisTemplateData: (input: {
    identity: Identity;
    version: string;
    mainBinaryPath: string;
    binaries?: Record<string, string>;
    licensePath?: string;
    installerIconPath?: string;
    installerHooksPath: string;
    pluginsPath: string;
    languageFiles: string[];
    estimatedSizeKb: number;
  }) => Record<string, unknown>;
  versionWithBuild: (version: string) => string;
  NSIS_TEMPLATE_DIR: string;
  NSIS_HOOKS_PATH: string;
};

type IdentityHelpers = {
  loadIdentity: (file: string) => Identity & { kind: "release" | "test" };
  RELEASE_IDENTITY_PATH: string;
  SMOKE_IDENTITY_PATH: string;
};

// @ts-expect-error ESM Node script outside the TS source tree.
const templateModule = await import("../../../scripts/release/bundler-template.mjs");
// @ts-expect-error ESM Node script outside the TS source tree.
const nsisModule = await import("../../../scripts/release/build-nsis-installer.mjs");
// @ts-expect-error ESM Node script outside the TS source tree.
const identityModule = await import("../../../scripts/release/windows-identity.mjs");
const { escapeNsis, renderNsisTemplate, renderWixTemplate } = templateModule as TemplateHelpers;
const { buildNsisTemplateData, versionWithBuild, NSIS_TEMPLATE_DIR, NSIS_HOOKS_PATH } =
  nsisModule as NsisHelpers;
const { loadIdentity, RELEASE_IDENTITY_PATH, SMOKE_IDENTITY_PATH } = identityModule as IdentityHelpers;

const template = fs.readFileSync(path.join(NSIS_TEMPLATE_DIR, "installer.nsi"), "utf8");
const hooks = fs.readFileSync(NSIS_HOOKS_PATH, "utf8");

function nsisData(identity: Identity) {
  return buildNsisTemplateData({
    identity,
    version: "2.0.0",
    mainBinaryPath: "C:\\stage\\skillport.exe",
    binaries: { "C:\\stage\\skillport-cli.exe": "skillport-cli.exe" },
    licensePath: "C:\\stage\\license_file",
    installerIconPath: "C:\\repo\\src-tauri\\icons\\icon.ico",
    installerHooksPath: "C:\\stage\\installer-hooks.nsh",
    pluginsPath: "C:\\tauri\\plugins\\x86-unicode",
    languageFiles: ["C:\\stage\\English.nsh"],
    estimatedSizeKb: 25590,
  });
}

describe("bundler template renderer", () => {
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

  // The WiX template needs `#unless`, padded mustaches, `../` parent paths
  // and tauri's `no_escape` escape function. Expected output again comes from
  // handlebars-rs 6.4.4 (w3-01 notes, hbs-ref `--wix`).
  it("renders the WiX subset: unless, parent paths and no escaping", () => {
    const rendered = renderWixTemplate(
      [
        '<P Name="{{ name }}"/>',
        "{{#unless license}}",
        "  <Skip/>",
        "{{/unless}}",
        "{{#each groups as |group| ~}}",
        "{{#each group.ext as |ext| ~}}",
        '<E Id="{{../../name}}.{{ext}}" D="{{group.description}}"/>',
        "{{/each~}}",
        "{{/each~}}",
        'Key="Software\\\\{{name}}"',
        "",
      ].join("\n"),
      { name: 'A&"B', license: "", groups: [{ ext: ["x", "y"], description: "<d>" }] },
    );
    expect(rendered).toBe(
      [
        '<P Name="A&"B"/>',
        "  <Skip/>",
        '<E Id="A&"B.x" D="<d>"/>',
        '<E Id="A&"B.y" D="<d>"/>',
        'Key="Software\\A&"B"',
        "",
      ].join("\n"),
    );
  });

  it("throws on Handlebars features the vendored templates do not use", () => {
    expect(() => renderNsisTemplate("{{#with x}}y{{/with}}", {})).toThrow(/Unsupported block/);
    expect(() => renderNsisTemplate("{{> partial}}", {})).toThrow(/Unsupported tag/);
    expect(() => renderNsisTemplate("{{{raw}}}", {})).toThrow(/Unsupported tag/);
    expect(() => renderNsisTemplate("{{lookup a b}}", {})).toThrow(/Unknown helper/);
    expect(() => renderNsisTemplate("{{#if a}}x", {})).toThrow(/Unclosed/);
    expect(() => renderNsisTemplate("{{list}}", { list: [1] })).toThrow(/list/);
    expect(() => renderNsisTemplate("{{../x}}", {})).toThrow(/parent/);
  });
});

describe("release-identity NSIS installer", () => {
  const release = loadIdentity(RELEASE_IDENTITY_PATH);
  const rendered = renderNsisTemplate(template, nsisData(release));

  it("renders the vendored template completely", () => {
    expect(rendered).not.toMatch(/\{\{|\}\}/);
  });

  // spec §6.3 items 1-2: same product name, publisher, identifier, install
  // mode and binary name as 1.x, so the per-user install directory
  // ($LOCALAPPDATA\SkillPort), the uninstall key (HKCU ...\Uninstall\SkillPort)
  // and HKCU\Software\bahayonghang\SkillPort are the 1.x ones.
  it("keeps the 1.x identity defines", () => {
    for (const line of [
      '!define MANUFACTURER "bahayonghang"',
      '!define PRODUCTNAME "SkillPort"',
      '!define BUNDLEID "com.bahayonghang.skillport"',
      '!define MAINBINARYNAME "skillport"',
      '!define INSTALLMODE "currentUser"',
      '!define ALLOWDOWNGRADES "false"',
      '!define VERSIONWITHBUILD "2.0.0.0"',
      '!define HOMEPAGE "https://github.com/bahayonghang/skillsport"',
      '!define UNINSTKEY "${WINDOWSUNINSTKEY}\\${PRODUCTNAME}"',
      'StrCpy $INSTDIR "$LOCALAPPDATA\\${PRODUCTNAME}"',
    ]) {
      expect(rendered).toContain(line);
    }
  });

  // spec §6.3 item 1: the template's own /P /S /UPDATE /R /ARGS handling.
  it("keeps the updater command-line handling of the 1.x template", () => {
    expect(rendered).toContain('${GetOptions} $CMDLINE "/P" $PassiveMode');
    expect(rendered).toContain('${GetOptions} $CMDLINE "/UPDATE" $UpdateMode');
    expect(rendered).toContain('${GetOptions} $CMDLINE "/R" $LaunchArgs');
    expect(rendered).toContain('${GetOptions} $CMDLINE "/ARGS" $LaunchArgs');
  });

  // spec §6.3 item 5.
  it("registers and unregisters skillport:// like the 1.x template", () => {
    expect(rendered).toContain('WriteRegStr SHCTX "Software\\Classes\\skillport" "URL Protocol" ""');
    expect(rendered).toContain(
      'WriteRegStr SHCTX "Software\\Classes\\skillport\\shell\\open\\command" "" "$\\"$INSTDIR\\${MAINBINARYNAME}.exe$\\" $\\"%1$\\""',
    );
    expect(rendered).toContain('DeleteRegKey SHCTX "Software\\Classes\\skillport"');
  });

  // The 1.x installer rendered these two lines (plus the same pair for
  // release-signature-verifier.exe) from its other bin targets.
  it("installs and removes skillport-cli.exe next to the app like 1.x", () => {
    expect(rendered).toContain('File /a "/oname=skillport-cli.exe" "C:\\stage\\skillport-cli.exe"');
    expect(rendered).toContain('Delete "$INSTDIR\\skillport-cli.exe"');
    expect(rendered).not.toContain("release-signature-verifier.exe");
  });

  // GPUI does not use WebView2; spec §6.3 item 4 is the installer hook.
  it("compiles WebView2 out and includes the SkillPort installer hooks", () => {
    expect(rendered).toContain('!define INSTALLWEBVIEW2MODE ""');
    expect(rendered).toContain('!include "C:\\stage\\installer-hooks.nsh"');
    expect(rendered).toContain('!addplugindir "C:\\tauri\\plugins\\x86-unicode"');
    expect(rendered).toContain('!include "C:\\stage\\English.nsh"');
  });

  it("derives VIProductVersion like tauri-bundler", () => {
    expect(versionWithBuild("2.0.0")).toBe("2.0.0.0");
    expect(versionWithBuild("2.0.0+17")).toBe("2.0.0.17");
    expect(versionWithBuild("2.0.0-rc.1+abc")).toBe("2.0.0.0");
    expect(() => versionWithBuild("2.0")).toThrow(/invalid app version/);
  });
});

describe("smoke-identity NSIS installer", () => {
  it("renders every identity value from the test identity", () => {
    const smoke = loadIdentity(SMOKE_IDENTITY_PATH);
    const rendered = renderNsisTemplate(template, nsisData(smoke));
    expect(rendered).toContain(`!define PRODUCTNAME "${smoke.productName}"`);
    expect(rendered).toContain(`!define BUNDLEID "${smoke.identifier}"`);
    expect(rendered).toContain(`"Software\\Classes\\${smoke.deepLinkSchemes[0]}"`);
    expect(rendered).not.toMatch(/"Software\\Classes\\skillport"/);
    expect(rendered).not.toContain('"SkillPort"');
  });
});

describe("SkillPort NSIS installer hooks", () => {
  // spec §6.3 item 4: delete the 1.x WebView2 data on install and upgrade.
  it("deletes the 1.x EBWebView directory after installing", () => {
    expect(hooks).toMatch(/!macro NSIS_HOOK_POSTINSTALL[\s\S]*SKILLPORT_DELETE_LEGACY_WEBVIEW_DATA[\s\S]*!macroend/);
    expect(hooks).toContain('RMDir /r "$LOCALAPPDATA\\${BUNDLEID}\\EBWebView"');
    // Only the then-empty parent goes, never recursively.
    expect(hooks).toContain('RMDir "$LOCALAPPDATA\\${BUNDLEID}"');
  });

  // An /UPDATE or silent upgrade skips the 1.x uninstaller, which knew this file.
  it("deletes the 1.x release-signature-verifier.exe after installing", () => {
    expect(hooks).toMatch(/!macro NSIS_HOOK_POSTINSTALL[\s\S]*SKILLPORT_DELETE_LEGACY_BINARIES[\s\S]*!macroend/);
    expect(hooks).toContain('Delete "$INSTDIR\\release-signature-verifier.exe"');
  });

  it("refuses install modes whose $LOCALAPPDATA is not the user's", () => {
    expect(hooks).toMatch(/!if "\$\{INSTALLMODE\}" != "currentUser"\s*\n\s*!error/);
  });
});
