/// <reference types="node" />

import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

type Identity = Record<string, unknown> & {
  productName: string;
  identifier: string;
  publisher: string;
  deepLinkSchemes: string[];
  wix: { language: string; upgradeCode: string };
};

type MsiHelpers = {
  buildWixTemplateData: (input: {
    identity: Identity;
    version: string;
    mainBinaryPath: string;
    binaries?: { guid: string; path: string; id: string }[];
    iconPath: string;
    licenseRtfPath?: string;
    componentRefs: string[];
  }) => Record<string, unknown>;
  wixVersion: (version: string) => string;
  wixIdentifier: (name: string) => string;
  wixBinary: (identity: Identity, name: string, binaryPath: string) => { guid: string; path: string; id: string };
  uuidV5: (namespace: Uint8Array, name: string) => string;
  TAURI_UUID_NAMESPACE: Uint8Array;
  licenseRtf: (text: string) => string;
  localeWxl: (language: string, productName: string) => string;
  renderCleanupFragment: (identity: Identity) => string;
  candleExtensions: (source: string) => string[];
  WIX_TEMPLATE_DIR: string;
  CLEANUP_COMPONENT_ID: string;
};

type TemplateHelpers = {
  renderWixTemplate: (template: string, data: Record<string, unknown>) => string;
};

type IdentityHelpers = {
  loadIdentity: (file: string) => Identity & { kind: "release" | "test" };
  RELEASE_IDENTITY_PATH: string;
  SMOKE_IDENTITY_PATH: string;
};

// @ts-expect-error ESM Node script outside the TS source tree.
const msiModule = await import("../../../scripts/release/build-msi-installer.mjs");
// @ts-expect-error ESM Node script outside the TS source tree.
const templateModule = await import("../../../scripts/release/bundler-template.mjs");
// @ts-expect-error ESM Node script outside the TS source tree.
const identityModule = await import("../../../scripts/release/windows-identity.mjs");
const {
  buildWixTemplateData,
  wixVersion,
  wixIdentifier,
  wixBinary,
  uuidV5,
  TAURI_UUID_NAMESPACE,
  licenseRtf,
  localeWxl,
  renderCleanupFragment,
  candleExtensions,
  WIX_TEMPLATE_DIR,
  CLEANUP_COMPONENT_ID,
} = msiModule as MsiHelpers;
const { renderWixTemplate } = templateModule as TemplateHelpers;
const { loadIdentity, RELEASE_IDENTITY_PATH, SMOKE_IDENTITY_PATH } = identityModule as IdentityHelpers;

const template = fs.readFileSync(path.join(WIX_TEMPLATE_DIR, "main.wxs"), "utf8");
const release = loadIdentity(RELEASE_IDENTITY_PATH);
const CLI_PATH = "C:\\stage\\bin\\skillport-cli.exe";

function wixData(identity: Identity) {
  return buildWixTemplateData({
    identity,
    version: "2.0.0",
    mainBinaryPath: "C:\\stage\\skillport.exe",
    binaries: [wixBinary(identity, "skillport-cli", CLI_PATH)],
    iconPath: "C:\\stage\\icon.ico",
    licenseRtfPath: "C:\\stage\\LICENSE.rtf",
    componentRefs: [CLEANUP_COMPONENT_ID],
  });
}

describe("WiX template data", () => {
  it("converts versions like tauri-bundler's convert_version", () => {
    expect(wixVersion("2.0.0")).toBe("2.0.0");
    expect(wixVersion("2.0.0+7")).toBe("2.0.0.7");
    expect(wixVersion("2.0.0-3")).toBe("2.0.0.3");
    expect(() => wixVersion("2.0.0-rc.1")).toThrow(/pre-release/);
    expect(() => wixVersion("256.0.0")).toThrow(/major/);
  });

  // Cross-checked with the Rust `uuid` crate in the w3-01 reference harness:
  // the `Path` component GUID tauri-bundler derives from the identifier.
  it("derives the Path component GUID from the identifier like tauri-bundler", () => {
    expect(uuidV5(TAURI_UUID_NAMESPACE, "com.bahayonghang.skillport")).toBe(
      "9942a466-d14e-5b86-b29d-5c43ab6bf2e0",
    );
    expect(wixData(release).path_component_guid).toBe(
      uuidV5(TAURI_UUID_NAMESPACE, "com.bahayonghang.skillport"),
    );
  });

  it("names extra binary components like tauri-bundler's wix_identifier", () => {
    expect(wixIdentifier("skillport-cli")).toBe("skillport_cli");
    expect(wixIdentifier("1st-tool!")).toBe("_1st_tool");
  });

  // tauri-bundler draws a random GUID per build; a stable one keeps the
  // component the same across builds.
  it("gives the skillport-cli component a GUID derived from the identifier", () => {
    const bin = wixBinary(release, "skillport-cli", CLI_PATH);
    expect(bin).toEqual({
      guid: uuidV5(TAURI_UUID_NAMESPACE, "com.bahayonghang.skillport.bin.skillport-cli"),
      path: CLI_PATH,
      id: "skillport_cli",
    });
    // Same value from the Rust `uuid` crate (w3-01 reference harness).
    expect(bin.guid).toBe("d4e46542-1cc1-5e68-9f30-8aef173d9a4a");
    expect(bin.guid).not.toBe(wixData(release).path_component_guid);
  });

  it("writes the license as tauri-bundler's RTF wrapper", () => {
    expect(licenseRtf("a\nb")).toBe(
      "{\\rtf1\\ansi\\ansicpg1252\\deff0\\nouicompat\\deflang1033{\\fonttbl{\\f0\\fnil\\fcharset0 Calibri;}}\n" +
        "{\\*\\generator Riched20 10.0.18362}\\viewkind4\\uc1\n" +
        "\\pard\\sa200\\sl276\\slmult1\\f0\\fs22\\lang9 a\\par b\\par\n}\n",
    );
  });

  it("builds the en-US localization file like tauri-bundler", () => {
    const wxl = localeWxl("en-US", "SkillPort");
    expect(wxl.startsWith('<WixLocalization Culture="en-us" xmlns="http://schemas.microsoft.com/wix/2006/localization">')).toBe(true);
    expect(wxl).toContain('<String Id="TauriLanguage">1033</String><String Id="TauriCodepage">1252</String>');
    expect(wxl).toContain("A newer version of SkillPort is already installed.");
    expect(wxl.endsWith("</WixLocalization>")).toBe(true);
  });
});

describe("release-identity MSI", () => {
  const rendered = renderWixTemplate(template, wixData(release));

  it("renders the vendored template completely", () => {
    expect(rendered).not.toMatch(/\{\{|\}\}/);
  });

  // spec §6.3 item 3 and the 1.x MSI identity.
  it("keeps the 1.x upgrade code, product name and install directory", () => {
    expect(rendered).toContain('UpgradeCode="28d41c68-f4a4-5134-b959-34babea58f7f"');
    expect(rendered).toContain('Name="SkillPort"');
    expect(rendered).toContain('Manufacturer="bahayonghang"');
    expect(rendered).toContain('Version="2.0.0"');
    expect(rendered).toContain('<Directory Id="INSTALLDIR" Name="SkillPort"/>');
    expect(rendered).toContain('Key="Software\\bahayonghang\\SkillPort"');
    expect(rendered).toContain('DowngradeErrorMessage="!(loc.DowngradeErrorMessage)" AllowSameVersionUpgrades="yes"');
  });

  // spec §6.3 item 5: the 1.x MSI writes the scheme under HKLM. Inside
  // `#each deep_link_protocols` the context is the scheme string, so
  // `{{bundle_id}}` renders empty in tauri-bundler 2.11.0 too (checked with
  // handlebars-rs 6.4.4): the 1.x MSI default value is "URL: protocol".
  it("registers skillport:// like the 1.x MSI", () => {
    expect(rendered).toContain('<RegistryKey Root="HKLM" Key="Software\\Classes\\skillport">');
    expect(rendered).toContain('<RegistryValue Type="string" Value="URL: protocol"/>');
    expect(rendered).toContain('<RegistryValue Type="string" Value="&quot;[!Path]&quot; &quot;%1&quot;" />');
  });

  // The 1.x MSI had the same component for skillport-cli.exe (and one for
  // release-signature-verifier.exe, which 2.0 does not ship).
  it("installs skillport-cli.exe next to the app like the 1.x MSI", () => {
    const bin = wixBinary(release, "skillport-cli", CLI_PATH);
    expect(rendered).toContain(`<Component Id="skillport_cli" Guid="${bin.guid}" Win64="$(var.Win64)">`);
    expect(rendered).toContain(`<File Id="Bin_skillport_cli" Source="${CLI_PATH}" KeyPath="yes"/>`);
    expect(rendered).toContain('<ComponentRef Id="skillport_cli"/>');
    expect(rendered).not.toContain("release-signature-verifier");
  });

  it("drops WebView2 and references the legacy WebView2 data cleanup component", () => {
    expect(rendered).not.toContain("MicrosoftEdgeWebview2Setup");
    expect(rendered).not.toContain("INSTALLED_WEBVIEW2_VERSION");
    expect(rendered).toContain(`<ComponentRef Id="${CLEANUP_COMPONENT_ID}"/>`);
  });
});

describe("legacy WebView2 data cleanup fragment", () => {
  // spec §6.3 item 4 for the MSI: RemoveFolderEx on install, scoped to
  // %LOCALAPPDATA%\<identifier>\EBWebView.
  it("removes %LOCALAPPDATA%\\<identifier>\\EBWebView on install", () => {
    const fragment = renderCleanupFragment(release);
    expect(fragment).toContain(`<Component Id="${CLEANUP_COMPONENT_ID}"`);
    expect(fragment).toContain('Value="[LocalAppDataFolder]com.bahayonghang.skillport\\EBWebView"');
    expect(fragment).toMatch(/<util:RemoveFolderEx On="install" Property="SKILLPORTLEGACYWEBVIEWDIR"\s*\/>/);
    expect(fragment).toContain('Key="Software\\bahayonghang\\SkillPort"');
    expect(candleExtensions(fragment)).toEqual(["WixUtilExtension.dll"]);
    expect(candleExtensions(renderWixTemplate(template, wixData(release)))).toEqual([]);
  });

  it("follows the test identity", () => {
    const smoke = loadIdentity(SMOKE_IDENTITY_PATH);
    const fragment = renderCleanupFragment(smoke);
    expect(fragment).toMatch(/<Property Id="SkillPortIdentityHash" Value="[0-9a-f]{64}"/);
    expect(fragment).toContain(`[LocalAppDataFolder]${smoke.identifier}\\EBWebView`);
    expect(fragment).not.toContain("com.bahayonghang.skillport\\");
  });
});
