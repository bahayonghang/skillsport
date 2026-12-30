import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "../lib/test-helpers.mjs";
const releaseArtifactModule = await import("../../release/release-artifacts.mjs");
const { expectedReleaseAssets, macosReleaseAssetNames, linuxReleaseAssetNames } = releaseArtifactModule;
describe("macOS and Linux release asset names", () => {
    it("keeps the 1.x names the release workflow copies to", () => {
        expect(macosReleaseAssetNames("2.0.0")).toEqual({
            dmg: "skillport_2.0.0_macos_universal.dmg",
            zip: "skillport_2.0.0_macos_universal.zip",
            tarGz: "skillport_2.0.0_macos_universal.tar.gz",
        });
        expect(linuxReleaseAssetNames("2.0.0", "x86_64")).toEqual({
            deb: "skillport_2.0.0_linux_x86_64.deb",
            rpm: "skillport_2.0.0_linux_x86_64.rpm",
            appImage: "skillport_2.0.0_linux_x86_64.AppImage",
        });
        expect(linuxReleaseAssetNames("2.0.0", "arm64")).toEqual({
            deb: "skillport_2.0.0_linux_arm64.deb",
            rpm: "skillport_2.0.0_linux_arm64.rpm",
            appImage: "skillport_2.0.0_linux_arm64.AppImage",
        });
    });
    it("names only assets the release inventory expects", () => {
        const inventory = expectedReleaseAssets("2.0.0", true);
        const names = [
            ...Object.values(macosReleaseAssetNames("2.0.0")),
            ...Object.values(linuxReleaseAssetNames("2.0.0", "x86_64")),
            ...Object.values(linuxReleaseAssetNames("2.0.0", "arm64")),
        ];
        for (const name of names)
            expect(inventory).toContain(name);
        expect(inventory.filter((name) => /_(macos|linux)_/.test(name)).sort()).toEqual([...names].sort());
    });
    it("rejects a Linux arch the release does not ship", () => {
        expect(() => linuxReleaseAssetNames("2.0.0", "aarch64")).toThrow(/x86_64 or arm64/);
    });
});
const repoRoot = path.resolve(import.meta.dirname, "../../..");
const readRepo = (relative) => fs.readFileSync(path.join(repoRoot, relative), "utf8");
const readJson = (relative) => JSON.parse(readRepo(relative));
// Canonical 2.0 release identity values (spec §6.3, preserved from 1.x).
const CANONICAL_IDENTITY = {
    productName: "SkillPort",
    identifier: "com.bahayonghang.skillport",
    deepLinkSchemes: ["skillport"],
};
const desktopAppId = readRepo("crates/skillport-desktop/src/app.rs").match(/pub const APP_ID: &str = "([^"]+)"/)?.[1];
const METAINFO_DEST = "/usr/share/metainfo/com.bahayonghang.skillport.metainfo.xml";
const NOTICES_DEST = "/usr/share/doc/skill-port/THIRD-PARTY-NOTICES.txt";
function decodeXmlEntities(text) {
    return text
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&quot;/g, '"')
        .replace(/&apos;/g, "'")
        .replace(/&amp;/g, "&");
}
function parseXmlAttributes(raw) {
    const attrs = {};
    for (const match of raw.matchAll(/([A-Za-z0-9_:-]+)\s*=\s*"([^"]*)"/g)) {
        attrs[match[1]] = decodeXmlEntities(match[2]);
    }
    return attrs;
}
function makeXmlElement(tagName, attrs) {
    return {
        tagName,
        attrs,
        children: [],
        textParts: [],
        get textContent() {
            return this.children.length === 0
                ? this.textParts.join("")
                : [...this.textParts, ...this.children.map((child) => child.textContent)].join("");
        },
        getAttribute(name) {
            return Object.hasOwn(this.attrs, name) ? this.attrs[name] : null;
        },
        getElementsByTagName(name) {
            const matches = [];
            const visit = (el) => {
                for (const child of el.children) {
                    if (child.tagName === name)
                        matches.push(child);
                    visit(child);
                }
            };
            visit(this);
            return matches;
        },
    };
}
function parseXml(text) {
    const cleaned = text
        .replace(/<\?[\s\S]*?\?>/g, "")
        .replace(/<!DOCTYPE[\s\S]*?>/gi, "")
        .replace(/<!--[\s\S]*?-->/g, "");
    const tokenRe = /<\/([A-Za-z0-9_:-]+)\s*>|<([A-Za-z0-9_:-]+)([^>]*?)(\/?)>/g;
    const stack = [];
    let root = null;
    let lastIndex = 0;
    let match;
    while ((match = tokenRe.exec(cleaned)) !== null) {
        if (match.index > lastIndex && stack.length > 0) {
            stack[stack.length - 1].textParts.push(decodeXmlEntities(cleaned.slice(lastIndex, match.index)));
        }
        lastIndex = tokenRe.lastIndex;
        const [, closingName, openName, rawAttrs, selfClosing] = match;
        if (closingName) {
            const popped = stack.pop();
            if (!popped || popped.tagName !== closingName) {
                throw new Error(`XML tag mismatch: expected </${popped?.tagName ?? "none"}>, got </${closingName}>`);
            }
            continue;
        }
        const element = makeXmlElement(openName, parseXmlAttributes(rawAttrs ?? ""));
        if (stack.length > 0) {
            stack[stack.length - 1].children.push(element);
        }
        else {
            if (root)
                throw new Error("XML has multiple root elements");
            root = element;
        }
        if (!selfClosing) {
            stack.push(element);
        }
    }
    if (stack.length > 0 || !root) {
        throw new Error("Malformed XML document");
    }
    return {
        documentElement: root,
        getElementsByTagName(name) {
            const results = root.tagName === name ? [root] : [];
            return [...results, ...root.getElementsByTagName(name)];
        },
    };
}
function plistValue(node) {
    switch (node.tagName) {
        case "string":
            return node.textContent ?? "";
        case "true":
            return true;
        case "false":
            return false;
        case "array":
            return [...node.children].map(plistValue);
        case "dict": {
            const dict = {};
            const children = [...node.children];
            for (let index = 0; index < children.length; index += 2) {
                expect(children[index].tagName).toBe("key");
                dict[children[index].textContent ?? ""] = plistValue(children[index + 1]);
            }
            return dict;
        }
        default:
            throw new Error(`unsupported plist element <${node.tagName}>`);
    }
}
function parsePlist(text) {
    const root = parseXml(text).documentElement;
    expect(root.tagName).toBe("plist");
    expect(root.children).toHaveLength(1);
    return plistValue(root.children[0]);
}
/** Desktop Entry spec subset: one group, unique keys, no blank values. */
function parseDesktopEntry(text) {
    const lines = text.split("\n").filter((line) => line.trim() !== "" && !line.startsWith("#"));
    expect(lines[0]).toBe("[Desktop Entry]");
    const entries = {};
    for (const line of lines.slice(1)) {
        const match = line.match(/^([A-Za-z0-9-]+)=(.+)$/);
        expect(match, `malformed line: ${line}`).not.toBeNull();
        const [, key, value] = match;
        expect(entries[key], `duplicate key ${key}`).toBeUndefined();
        entries[key] = value;
    }
    return entries;
}
describe("macOS packaging configuration", () => {
    const config = readJson("packaging/macos/cargo-packager.json");
    it("keeps the canonical bundle identity and ships skillport with skillport-cli", () => {
        expect(config.productName).toBe(CANONICAL_IDENTITY.productName);
        expect(config.identifier).toBe(CANONICAL_IDENTITY.identifier);
        expect(config.formats).toEqual(["app", "dmg"]);
        expect(config.binaries).toEqual([{ path: "skillport", main: true }, { path: "skillport-cli" }]);
        for (const relative of [...config.icons, config.licenseFile, ...(config.resources ?? []), config.macos?.infoPlistPath ?? ""]) {
            expect(fs.existsSync(path.resolve(repoRoot, "packaging/macos", relative)), relative).toBe(true);
        }
        expect(config.resources).toEqual(["../../THIRD-PARTY-NOTICES.txt"]);
        expect(config.icons.every((icon) => icon.endsWith(".icns"))).toBe(true);
    });
    it("registers the skillport URL scheme in Info.plist", () => {
        expect(config.macos?.infoPlistPath).toBe("Info.plist");
        // The scheme lives in Info.plist only, so there is one source for CFBundleURLTypes.
        expect(config.deepLinkProtocols).toBeUndefined();
        const plist = parsePlist(readRepo("packaging/macos/Info.plist"));
        expect(plist.CFBundleURLTypes).toEqual([
            {
                CFBundleURLName: "com.bahayonghang.skillport skillport",
                CFBundleTypeRole: "Editor",
                CFBundleURLSchemes: CANONICAL_IDENTITY.deepLinkSchemes,
            },
        ]);
        // Identity keys come from the packager config; the plist must not override them.
        expect(Object.keys(plist).sort()).toEqual(["CFBundleURLTypes"]);
    });
});
describe("identity shared with the Windows installers", () => {
    const windows = readJson("packaging/windows/skillport.json");
    it.each(["macos", "linux"])("%s uses the Windows release identity", (platform) => {
        const config = readJson(`packaging/${platform}/cargo-packager.json`);
        expect({
            productName: config.productName,
            identifier: config.identifier,
            publisher: config.publisher,
            mainBinary: config.binaries.find((binary) => binary.main)?.path,
            homepage: config.homepage,
            description: config.description,
            longDescription: config.longDescription,
        }).toEqual({
            productName: windows.productName,
            identifier: windows.identifier,
            publisher: windows.publisher,
            mainBinary: windows.mainBinaryName,
            homepage: windows.homepage,
            description: windows.shortDescription,
            longDescription: windows.longDescription,
        });
    });
    it("registers the same deep-link schemes as the Windows installers", () => {
        const plist = parsePlist(readRepo("packaging/macos/Info.plist"));
        const urlTypes = plist.CFBundleURLTypes;
        expect(urlTypes.flatMap((type) => type.CFBundleURLSchemes)).toEqual(windows.deepLinkSchemes);
        const mime = parseDesktopEntry(readRepo("packaging/linux/skillport.desktop")).MimeType;
        expect(mime).toBe(windows.deepLinkSchemes.map((scheme) => `x-scheme-handler/${scheme};`).join(""));
    });
});
describe("Linux packaging configuration", () => {
    const config = readJson("packaging/linux/cargo-packager.json");
    it("keeps the canonical identity and Debian package name", () => {
        expect(config.productName).toBe(CANONICAL_IDENTITY.productName);
        expect(config.identifier).toBe(CANONICAL_IDENTITY.identifier);
        expect(config.formats).toEqual(["deb", "appimage"]);
        expect(config.binaries).toEqual([{ path: "skillport", main: true }, { path: "skillport-cli" }]);
        // tauri-bundler 2.11.0 wrote `Package: skill-port` (kebab-case product name); a different
        // name would install beside 1.x instead of upgrading it.
        expect(config.deb?.packageName).toBe("skill-port");
        for (const relative of [...config.icons, config.licenseFile, config.deb?.desktopTemplate ?? ""]) {
            expect(fs.existsSync(path.resolve(repoRoot, "packaging/linux", relative)), relative).toBe(true);
        }
        expect(config.icons.every((icon) => icon.endsWith(".png"))).toBe(true);
    });
    it("installs the AppStream metainfo and THIRD-PARTY-NOTICES.txt in the deb and the AppImage", () => {
        const source = "com.bahayonghang.skillport.metainfo.xml";
        const expected = { [source]: METAINFO_DEST, "../../THIRD-PARTY-NOTICES.txt": NOTICES_DEST };
        expect(config.deb?.files).toEqual(expected);
        expect(config.appimage?.files).toEqual(expected);
    });
    it("ships a static desktop entry that handles skillport:// links", () => {
        const text = readRepo("packaging/linux/skillport.desktop");
        // cargo-packager renders the file as a Handlebars template; a static file renders unchanged.
        expect(text).not.toContain("{{");
        expect(text).not.toContain("\r");
        const entry = parseDesktopEntry(text);
        expect(entry).toMatchObject({
            Type: "Application",
            Name: "SkillPort",
            Exec: "skillport %u",
            Icon: "skillport",
            Terminal: "false",
            MimeType: "x-scheme-handler/skillport;",
            StartupWMClass: desktopAppId,
        });
        expect(entry.Categories).toMatch(/^Development;/);
        expect(entry.Categories.endsWith(";")).toBe(true);
    });
    it("ships AppStream metainfo that points at the installed desktop entry", () => {
        const doc = parseXml(readRepo(`packaging/linux/com.bahayonghang.skillport.metainfo.xml`));
        const text = (tag) => doc.getElementsByTagName(tag)[0]?.textContent?.trim();
        expect(doc.documentElement.tagName).toBe("component");
        expect(doc.documentElement.getAttribute("type")).toBe("desktop-application");
        expect(text("id")).toBe(CANONICAL_IDENTITY.identifier);
        expect(text("name")).toBe("SkillPort");
        expect(text("metadata_license")).toBe("CC0-1.0");
        expect(text("project_license")).toBe("Apache-2.0");
        // cargo-packager names the entry after the main binary: usr/share/applications/skillport.desktop.
        expect(text("launchable")).toBe("skillport.desktop");
        expect(text("binary")).toBe("skillport");
    });
});
const unixModule = (await import("../../release/build-unix-artifacts.mjs"));
const { TOOL_VERSIONS, planUnixPackaging, rpmVersion, checkToolVersion, toToml } = unixModule;
const repoPath = (...parts) => path.join(repoRoot, ...parts);
describe("Unix packaging plan", () => {
    it("pins the packaging tools", () => {
        expect(TOOL_VERSIONS).toEqual({ cargoPackager: "0.11.8", cargoGenerateRpm: "0.21.1" });
        expect(() => checkToolVersion("cargo-packager 0.11.8\n", "cargo-packager", "0.11.8")).not.toThrow();
        expect(() => checkToolVersion("cargo-packager 0.12.0\n", "cargo-packager", "0.11.8")).toThrow(/cargo install --locked cargo-packager --version 0.11.8/);
    });
    it("builds a universal .app and .dmg and names the 1.x macOS assets", () => {
        const out = repoPath("release-assets");
        const plan = planUnixPackaging({ platform: "macos", version: "2.0.0", outDir: out });
        const work = repoPath("target", "unix-packaging", "macos-universal");
        expect(plan.targetTriple).toBe("universal-apple-darwin");
        expect(plan.workDir).toBe(work);
        expect(plan.stage).toEqual([
            {
                output: path.join(work, "bin", "skillport"),
                inputs: [
                    repoPath("target", "aarch64-apple-darwin", "release", "skillport"),
                    repoPath("target", "x86_64-apple-darwin", "release", "skillport"),
                ],
            },
            {
                output: path.join(work, "bin", "skillport-cli"),
                inputs: [
                    repoPath("target", "aarch64-apple-darwin", "release", "skillport-cli"),
                    repoPath("target", "x86_64-apple-darwin", "release", "skillport-cli"),
                ],
            },
        ]);
        expect(plan.packagerConfig).toMatchObject({
            version: "2.0.0",
            targetTriple: "universal-apple-darwin",
            binariesDir: path.join(work, "bin"),
            outDir: path.join(work, "out"),
            formats: ["app", "dmg"],
            licenseFile: repoPath("LICENSE"),
            resources: [repoPath("THIRD-PARTY-NOTICES.txt")],
            icons: [repoPath("packaging", "icons", "icon.icns")],
            macos: { minimumSystemVersion: "10.15", infoPlistPath: repoPath("packaging", "macos", "Info.plist") },
        });
        expect(plan.packagerConfigPath).toBe(path.join(work, "cargo-packager.json"));
        const app = path.join(work, "out", "SkillPort.app");
        expect(plan.commands).toEqual([
            { command: "cargo", args: ["packager", "--config", plan.packagerConfigPath] },
            { command: "ditto", args: ["-c", "-k", "--keepParent", app, path.join(out, "skillport_2.0.0_macos_universal.zip")] },
            {
                command: "tar",
                args: ["-C", path.join(work, "out"), "-czf", path.join(out, "skillport_2.0.0_macos_universal.tar.gz"), "SkillPort.app"],
            },
        ]);
        expect(plan.outputs).toEqual({
            dmg: { from: path.join(work, "out", "SkillPort_2.0.0_universal.dmg"), to: path.join(out, "skillport_2.0.0_macos_universal.dmg") },
        });
        expect(plan.rpmMetadata).toBeUndefined();
    });
    it("builds deb and AppImage with cargo-packager and the rpm with cargo-generate-rpm", () => {
        const out = repoPath("release-assets");
        const plan = planUnixPackaging({ platform: "linux", arch: "x86_64", version: "2.0.0", outDir: out });
        const work = repoPath("target", "unix-packaging", "linux-x86_64");
        expect(plan.targetTriple).toBe("x86_64-unknown-linux-gnu");
        expect(plan.stage).toEqual([
            { output: path.join(work, "bin", "skillport"), inputs: [repoPath("target", "release", "skillport")] },
            { output: path.join(work, "bin", "skillport-cli"), inputs: [repoPath("target", "release", "skillport-cli")] },
        ]);
        expect(plan.packagerConfig).toMatchObject({
            version: "2.0.0",
            targetTriple: "x86_64-unknown-linux-gnu",
            formats: ["deb", "appimage"],
            deb: {
                packageName: "skill-port",
                desktopTemplate: repoPath("packaging", "linux", "skillport.desktop"),
                files: {
                    [repoPath("packaging", "linux", "com.bahayonghang.skillport.metainfo.xml")]: METAINFO_DEST,
                    [repoPath("THIRD-PARTY-NOTICES.txt")]: NOTICES_DEST,
                },
            },
            appimage: {
                files: {
                    [repoPath("packaging", "linux", "com.bahayonghang.skillport.metainfo.xml")]: METAINFO_DEST,
                    [repoPath("THIRD-PARTY-NOTICES.txt")]: NOTICES_DEST,
                },
            },
        });
        expect(plan.commands).toEqual([
            { command: "cargo", args: ["packager", "--config", plan.packagerConfigPath] },
            {
                command: "cargo",
                args: [
                    "generate-rpm",
                    // A directory: cargo-generate-rpm 0.21.1 reads <dir>/Cargo.toml. The script writes a
                    // manifest there that holds only the rpm metadata, so the crate's Cargo.toml stays clean.
                    "--package",
                    path.join(work, "rpm"),
                    "--arch",
                    "x86_64",
                    "--auto-req",
                    "builtin",
                    "--payload-compress",
                    "gzip",
                    "--output",
                    path.join(out, "skillport_2.0.0_linux_x86_64.rpm"),
                ],
            },
        ]);
        expect(plan.outputs).toEqual({
            deb: { from: path.join(work, "out", "skillport_2.0.0_amd64.deb"), to: path.join(out, "skillport_2.0.0_linux_x86_64.deb") },
            appImage: {
                from: path.join(work, "out", "skillport_2.0.0_x86_64.AppImage"),
                to: path.join(out, "skillport_2.0.0_linux_x86_64.AppImage"),
            },
        });
    });
    it("maps arm64 to the aarch64 triple, deb arch and rpm arch", () => {
        const plan = planUnixPackaging({ platform: "linux", arch: "arm64", version: "2.0.0" });
        expect(plan.targetTriple).toBe("aarch64-unknown-linux-gnu");
        expect(plan.commands[1].args).toContain("aarch64");
        expect(Object.values(plan.outputs).map((output) => path.basename(output.from))).toEqual([
            "skillport_2.0.0_arm64.deb",
            "skillport_2.0.0_aarch64.AppImage",
        ]);
        expect(Object.values(plan.outputs).map((output) => path.basename(output.to))).toEqual([
            "skillport_2.0.0_linux_arm64.deb",
            "skillport_2.0.0_linux_arm64.AppImage",
        ]);
    });
    it("puts the same files in the rpm as cargo-packager puts in the deb", () => {
        const plan = planUnixPackaging({ platform: "linux", arch: "x86_64", version: "2.0.0" });
        const work = repoPath("target", "unix-packaging", "linux-x86_64");
        expect(plan.rpmManifestPath).toBe(path.join(work, "rpm", "Cargo.toml"));
        expect(plan.rpmMetadata).toMatchObject({
            name: "skill-port",
            version: "2.0.0",
            release: "1",
            license: "Apache-2.0",
            summary: "AI Agent Skills Manager",
            url: "https://github.com/bahayonghang/skillsport",
        });
        expect(plan.rpmMetadata?.assets).toEqual([
            { source: path.join(work, "bin", "skillport"), dest: "/usr/bin/skillport", mode: "755" },
            { source: path.join(work, "bin", "skillport-cli"), dest: "/usr/bin/skillport-cli", mode: "755" },
            {
                source: repoPath("packaging", "linux", "skillport.desktop"),
                dest: "/usr/share/applications/skillport.desktop",
                mode: "644",
            },
            { source: repoPath("packaging", "linux", "com.bahayonghang.skillport.metainfo.xml"), dest: METAINFO_DEST, mode: "644" },
            { source: repoPath("THIRD-PARTY-NOTICES.txt"), dest: NOTICES_DEST, mode: "644" },
            { source: repoPath("packaging", "icons", "32x32.png"), dest: "/usr/share/icons/hicolor/32x32/apps/skillport.png", mode: "644" },
            { source: repoPath("packaging", "icons", "128x128.png"), dest: "/usr/share/icons/hicolor/128x128/apps/skillport.png", mode: "644" },
            {
                source: repoPath("packaging", "icons", "128x128@2x.png"),
                dest: "/usr/share/icons/hicolor/256x256@2/apps/skillport.png",
                mode: "644",
            },
            { source: repoPath("packaging", "icons", "icon.png"), dest: "/usr/share/icons/hicolor/512x512/apps/skillport.png", mode: "644" },
        ]);
        // Linked libraries come from --auto-req builtin; these two are dlopen()ed, so ldd cannot see them.
        expect(plan.rpmMetadata?.requires).toEqual({
            "libwayland-client.so.0()(64bit)": "*",
            "libvulkan.so.1()(64bit)": "*",
        });
    });
    it("converts semver pre-releases to the rpm version form tauri used", () => {
        expect(rpmVersion("2.0.0")).toBe("2.0.0");
        expect(rpmVersion("2.0.0-beta.1")).toBe("2.0.0~beta.1");
        expect(rpmVersion("2.0.0-rc-1+build.5")).toBe("2.0.0~rc.1+build.5");
    });
    it("writes nested tables with dotted headers", () => {
        expect(toToml({ package: { name: "x", metadata: { "generate-rpm": { release: "1", requires: { a: "*" } } } } })).toBe([
            "[package]",
            'name = "x"',
            "",
            "[package.metadata.generate-rpm]",
            'release = "1"',
            "",
            "[package.metadata.generate-rpm.requires]",
            'a = "*"',
            "",
        ].join("\n"));
    });
    it("writes TOML that quotes keys and escapes paths", () => {
        expect(toToml({
            name: "skill-port",
            assets: [{ source: "C:\\work\\bin\\skillport", dest: "/usr/bin/skillport", mode: "755" }],
            requires: { "libvulkan.so.1()(64bit)": "*" },
        })).toBe([
            'name = "skill-port"',
            'assets = [{ source = "C:\\\\work\\\\bin\\\\skillport", dest = "/usr/bin/skillport", mode = "755" }]',
            "",
            "[requires]",
            '"libvulkan.so.1()(64bit)" = "*"',
            "",
        ].join("\n"));
    });
    it("rejects a platform or arch the release does not build", () => {
        expect(() => planUnixPackaging({ platform: "windows", version: "2.0.0" })).toThrow(/macos or linux/);
        expect(() => planUnixPackaging({ platform: "linux", arch: "riscv64", version: "2.0.0" })).toThrow(/x86_64 or arm64/);
        expect(() => planUnixPackaging({ platform: "macos", arch: "arm64", version: "2.0.0" })).toThrow(/universal/);
    });
});
const { buildUnixArtifacts } = unixModule;
describe("Unix packaging run", () => {
    const roots = [];
    afterEach(() => {
        for (const root of roots.splice(0))
            fs.rmSync(root, { recursive: true, force: true });
    });
    function scratch() {
        const root = fs.mkdtempSync(path.join(os.tmpdir(), "skillport-unix-pkg-"));
        roots.push(root);
        return root;
    }
    /** Stands in for cargo-packager, cargo-generate-rpm, lipo, ditto and tar: writes their outputs. */
    function fakeTools(plan, versions = { packager: "0.11.8", rpm: "0.21.1" }) {
        const calls = [];
        const touch = (file) => {
            fs.mkdirSync(path.dirname(file), { recursive: true });
            fs.writeFileSync(file, `fake:${path.basename(file)}`);
        };
        const run = (command, args, options = {}) => {
            calls.push({ command, args, cwd: options.cwd });
            if (args.includes("--version")) {
                return args[0] === "packager" ? `cargo-packager ${versions.packager}\n` : `cargo-generate-rpm ${versions.rpm}\n`;
            }
            if (command === "lipo")
                touch(args[args.indexOf("-output") + 1]);
            if (args[0] === "packager")
                for (const output of Object.values(plan.outputs))
                    touch(output.from);
            if (args[0] === "generate-rpm")
                touch(args[args.indexOf("--output") + 1]);
            if (command === "ditto")
                touch(args[args.length - 1]);
            if (command === "tar")
                touch(args[args.indexOf("-czf") + 1]);
            return "";
        };
        return { calls, run };
    }
    function seedBinaries(plan) {
        for (const input of plan.stage.flatMap((item) => item.inputs)) {
            fs.mkdirSync(path.dirname(input), { recursive: true });
            fs.writeFileSync(input, `bin:${input}`);
        }
    }
    it("stages the binaries, writes both configs and copies the Linux assets to their release names", () => {
        const root = scratch();
        const plan = planUnixPackaging({ platform: "linux", arch: "arm64", version: "2.0.0", outDir: path.join(root, "assets"), targetDir: path.join(root, "target") });
        seedBinaries(plan);
        const { calls, run } = fakeTools(plan);
        const built = buildUnixArtifacts(plan, { run });
        expect(built.map((file) => path.basename(file)).sort()).toEqual([
            "skillport_2.0.0_linux_arm64.AppImage",
            "skillport_2.0.0_linux_arm64.deb",
            "skillport_2.0.0_linux_arm64.rpm",
        ]);
        expect(fs.readFileSync(path.join(plan.workDir, "bin", "skillport"), "utf8")).toContain("skillport");
        expect(JSON.parse(fs.readFileSync(plan.packagerConfigPath, "utf8"))).toEqual(plan.packagerConfig);
        const toml = fs.readFileSync(plan.rpmManifestPath, "utf8");
        expect(toml).toContain("[package.metadata.generate-rpm]");
        expect(toml).toContain('name = "skill-port"');
        expect(toml).toContain('dest = "/usr/share/applications/skillport.desktop"');
        expect(calls.filter((call) => !call.args.includes("--version")).map((call) => [call.command, call.args[0]])).toEqual([
            ["cargo", "packager"],
            ["cargo", "generate-rpm"],
        ]);
        expect(calls.every((call) => call.cwd === undefined || call.cwd === repoRoot)).toBe(true);
    });
    it("merges the two macOS slices with lipo and builds dmg, zip and tar.gz", () => {
        const root = scratch();
        const plan = planUnixPackaging({ platform: "macos", version: "2.0.0", outDir: path.join(root, "assets"), targetDir: path.join(root, "target") });
        seedBinaries(plan);
        const { calls, run } = fakeTools(plan);
        const built = buildUnixArtifacts(plan, { run });
        expect(built.map((file) => path.basename(file)).sort()).toEqual([
            "skillport_2.0.0_macos_universal.dmg",
            "skillport_2.0.0_macos_universal.tar.gz",
            "skillport_2.0.0_macos_universal.zip",
        ]);
        expect(calls.filter((call) => call.command === "lipo").map((call) => path.basename(call.args[call.args.length - 1]))).toEqual([
            "skillport",
            "skillport-cli",
        ]);
    });
    it("stops before staging when a pinned tool has another version or a binary is missing", () => {
        const root = scratch();
        const plan = planUnixPackaging({ platform: "linux", arch: "x86_64", version: "2.0.0", outDir: path.join(root, "assets"), targetDir: path.join(root, "target") });
        expect(() => buildUnixArtifacts(plan, fakeTools(plan, { packager: "0.11.8", rpm: "0.20.0" }))).toThrow(/cargo-generate-rpm 0\.21\.1 is required, found 0\.20\.0/);
        expect(() => buildUnixArtifacts(plan, fakeTools(plan))).toThrow(/skillport not found; build it first/);
        expect(fs.existsSync(plan.workDir)).toBe(false);
    });
    it("fixes cached Linux AppRun permissions to 0755 and retries cargo packager once on cold cache", () => {
        const root = scratch();
        const xdgCache = path.join(root, "xdg-cache");
        const appRun = path.join(xdgCache, ".cargo-packager", "AppImage", "AppRun-x86_64");
        const plan = planUnixPackaging({ platform: "linux", arch: "x86_64", version: "2.0.0", outDir: path.join(root, "assets"), targetDir: path.join(root, "target") });
        seedBinaries(plan);
        const { calls, run: baseRun } = fakeTools(plan);
        let packagerAttempts = 0;
        const run = (command, args, options = {}) => {
            if (command === "cargo" && args[0] === "packager" && !args.includes("--version")) {
                packagerAttempts += 1;
                if (packagerAttempts === 1) {
                    calls.push({ command, args, cwd: options.cwd });
                    fs.mkdirSync(path.dirname(appRun), { recursive: true });
                    fs.writeFileSync(appRun, "#!/bin/sh\n");
                    fs.chmodSync(appRun, 0o764);
                    throw new Error("appimagetool rejected AppRun mode 0744");
                }
                if (process.platform !== "win32") {
                    expect(fs.statSync(appRun).mode & 0o755).toBe(0o755);
                }
            }
            return baseRun(command, args, options);
        };
        const built = buildUnixArtifacts(plan, { run, env: { XDG_CACHE_HOME: xdgCache } });
        expect(built.map((file) => path.basename(file)).sort()).toEqual([
            "skillport_2.0.0_linux_x86_64.AppImage",
            "skillport_2.0.0_linux_x86_64.deb",
            "skillport_2.0.0_linux_x86_64.rpm",
        ]);
        expect(packagerAttempts).toBe(2);
    });
    it("repairs pre-cached Linux AppRun permissions before cargo packager runs", () => {
        const root = scratch();
        const xdgCache = path.join(root, "xdg-cache-warm");
        const appRun = path.join(xdgCache, ".cargo-packager", "AppImage", "AppRun-x86_64");
        fs.mkdirSync(path.dirname(appRun), { recursive: true });
        fs.writeFileSync(appRun, "#!/bin/sh\n");
        fs.chmodSync(appRun, 0o764);
        const plan = planUnixPackaging({ platform: "linux", arch: "x86_64", version: "2.0.0", outDir: path.join(root, "assets"), targetDir: path.join(root, "target") });
        seedBinaries(plan);
        const { run: baseRun } = fakeTools(plan);
        let packagerAttempts = 0;
        const run = (command, args, options = {}) => {
            if (command === "cargo" && args[0] === "packager" && !args.includes("--version")) {
                packagerAttempts += 1;
                if (process.platform !== "win32") {
                    expect(fs.statSync(appRun).mode & 0o755).toBe(0o755);
                }
            }
            return baseRun(command, args, options);
        };
        buildUnixArtifacts(plan, { run, env: { XDG_CACHE_HOME: xdgCache } });
        expect(packagerAttempts).toBe(1);
    });
    it("does not retry cargo packager when an unrelated error occurs without a cached AppRun", () => {
        const root = scratch();
        const xdgCache = path.join(root, "xdg-cache-empty");
        const plan = planUnixPackaging({ platform: "linux", arch: "x86_64", version: "2.0.0", outDir: path.join(root, "assets"), targetDir: path.join(root, "target") });
        seedBinaries(plan);
        const { run: baseRun } = fakeTools(plan);
        let packagerAttempts = 0;
        const run = (command, args, options = {}) => {
            if (command === "cargo" && args[0] === "packager" && !args.includes("--version")) {
                packagerAttempts += 1;
                throw new Error("real packager failure");
            }
            return baseRun(command, args, options);
        };
        expect(() => buildUnixArtifacts(plan, { run, env: { XDG_CACHE_HOME: xdgCache } })).toThrow(/real packager failure/);
        expect(packagerAttempts).toBe(1);
    });
});
describe("build-unix-artifacts CLI", () => {
    const script = repoPath("scripts", "release", "build-unix-artifacts.mjs");
    const cli = (...args) => spawnSync(process.execPath, [script, ...args], { cwd: repoRoot, encoding: "utf8" });
    it("prints the plan without building in --dry-run, defaulting to the package.json version", () => {
        const target = fs.mkdtempSync(path.join(os.tmpdir(), "skillport-unix-cli-"));
        try {
            const result = cli("--platform", "linux", "--arch", "x86_64", "--target-dir", target, "--dry-run");
            expect(result.status, result.stderr).toBe(0);
            const plan = JSON.parse(result.stdout);
            const version = readJson("package.json").version;
            expect(plan.packagerConfig.version).toBe(version);
            expect(Object.values(plan.outputs).map((output) => output.to)).toEqual([
                path.join(target, "release", "bundle", "linux", `skillport_${version}_linux_x86_64.deb`),
                path.join(target, "release", "bundle", "linux", `skillport_${version}_linux_x86_64.AppImage`),
            ]);
            expect(fs.readdirSync(target)).toEqual([]);
        }
        finally {
            fs.rmSync(target, { recursive: true, force: true });
        }
    });
    it("fails with a usage error for an unknown flag or platform", () => {
        expect(cli("--platform", "linux", "--arch", "x86_64", "--bogus", "1").stderr).toMatch(/Unknown argument: --bogus/);
        const result = cli("--platform", "freebsd", "--dry-run");
        expect(result.status).toBe(1);
        expect(result.stderr).toMatch(/macos or linux/);
    });
});
