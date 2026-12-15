import { readdirSync, readFileSync } from "node:fs";
import { extname, join, relative, resolve } from "node:path";
export const REPO_ROOT = resolve(process.cwd());
// Domain code lives in skillport-core.
export const SCAN_ROOTS = {
    servicesCommands: ["crates/skillport-core/src/services"],
    wideRepoFns: ["crates/skillport-core/src"],
    repoFunctionOwners: "crates/skillport-core/src/db/repos/*_repo.rs",
};
const REPOS_ROOT = join(REPO_ROOT, "crates", "skillport-core", "src", "db", "repos");
export const MIGRATION_TREES = [
    "crates/skillport-core/src/services/central_updates",
    "crates/skillport-core/src/services/skills_cli",
    "crates/skillport-core/src/services/installation",
];
export const TEST_FILE_ALLOWLIST = {
    directorySegments: ["tests"],
    exactBasenames: ["tests.rs"],
    basenameSuffixes: ["_tests.rs"],
    basenamePrefixes: ["test_"],
};
export const FACADE_AND_OWNER_EXCLUSIONS = [
    "crates/skillport-core/src/db/mod.rs",
    "crates/skillport-core/src/db/repos/**",
];
export function toRepoPath(file) {
    return relative(REPO_ROOT, file).replace(/\\/g, "/");
}
export function walkRsFiles(dir) {
    const entries = [];
    const stack = [dir];
    while (stack.length > 0) {
        const current = stack.pop();
        for (const entry of readdirSync(current, { withFileTypes: true })) {
            const full = join(current, entry.name);
            if (entry.isDirectory()) {
                stack.push(full);
                continue;
            }
            if (entry.isFile() && extname(entry.name) === ".rs") {
                entries.push(full);
            }
        }
    }
    return entries.sort();
}
export function isAllowlistedTestFile(repoPath) {
    const parts = repoPath.split("/");
    const base = parts[parts.length - 1] ?? "";
    if (parts.some((part) => TEST_FILE_ALLOWLIST.directorySegments.includes(part))) {
        return true;
    }
    if (TEST_FILE_ALLOWLIST.exactBasenames.includes(base)) {
        return true;
    }
    if (TEST_FILE_ALLOWLIST.basenameSuffixes.some((suffix) => base.endsWith(suffix))) {
        return true;
    }
    if (TEST_FILE_ALLOWLIST.basenamePrefixes.some((prefix) => base.startsWith(prefix))) {
        return true;
    }
    return false;
}
export function inMigrationTree(repoPath) {
    return MIGRATION_TREES.some((tree) => repoPath === tree || repoPath.startsWith(`${tree}/`));
}
export function isFacadeOrOwnerPath(repoPath) {
    return (repoPath === "crates/skillport-core/src/db/mod.rs"
        || repoPath.startsWith("crates/skillport-core/src/db/repos/"));
}
export function stripRustCommentsAndStrings(source) {
    let out = "";
    let i = 0;
    const n = source.length;
    while (i < n) {
        const c = source[i];
        const next = i + 1 < n ? source[i + 1] : "";
        if (c === "/" && next === "/") {
            out += "  ";
            i += 2;
            while (i < n && source[i] !== "\n") {
                out += source[i] === "\r" ? "\r" : " ";
                i += 1;
            }
            continue;
        }
        if (c === "/" && next === "*") {
            out += "  ";
            i += 2;
            let depth = 1;
            while (i < n && depth > 0) {
                if (source[i] === "/" && i + 1 < n && source[i + 1] === "*") {
                    out += "  ";
                    i += 2;
                    depth += 1;
                    continue;
                }
                if (source[i] === "*" && i + 1 < n && source[i + 1] === "/") {
                    out += "  ";
                    i += 2;
                    depth -= 1;
                    continue;
                }
                out += source[i] === "\n" || source[i] === "\r" ? source[i] : " ";
                i += 1;
            }
            continue;
        }
        if (c === "b" && next === "'") {
            out += "b";
            i += 1;
            continue;
        }
        if (c === "b" &&
            (next === '"' ||
                (next === "r" && i + 2 < n && (source[i + 2] === '"' || source[i + 2] === "#")))) {
            out += "b";
            i += 1;
            continue;
        }
        if (c === "r" && (next === '"' || next === "#")) {
            let hashes = 0;
            let j = i + 1;
            while (j < n && source[j] === "#") {
                hashes += 1;
                j += 1;
            }
            if (j < n && source[j] === '"') {
                out += " ".repeat(j - i + 1);
                i = j + 1;
                const closer = `"${"#".repeat(hashes)}`;
                while (i < n) {
                    if (source.slice(i, i + closer.length) === closer) {
                        out += " ".repeat(closer.length);
                        i += closer.length;
                        break;
                    }
                    out += source[i] === "\n" || source[i] === "\r" ? source[i] : " ";
                    i += 1;
                }
                continue;
            }
        }
        if (c === '"') {
            out += " ";
            i += 1;
            while (i < n) {
                if (source[i] === "\\") {
                    out += "  ";
                    i += 2;
                    continue;
                }
                if (source[i] === '"') {
                    out += " ";
                    i += 1;
                    break;
                }
                out += source[i] === "\n" || source[i] === "\r" ? source[i] : " ";
                i += 1;
            }
            continue;
        }
        if (c === "'") {
            out += " ";
            i += 1;
            if (i < n && source[i] === "\\") {
                out += "  ";
                i += 2;
            }
            else if (i < n) {
                out += " ";
                i += 1;
            }
            if (i < n && source[i] === "'") {
                out += " ";
                i += 1;
            }
            continue;
        }
        out += c;
        i += 1;
    }
    return out;
}
function lineNumberAt(source, index) {
    let line = 1;
    for (let i = 0; i < index && i < source.length; i += 1) {
        if (source[i] === "\n") {
            line += 1;
        }
    }
    return line;
}
export function loadRepoFunctions() {
    const fnToOwner = new Map();
    const files = walkRsFiles(REPOS_ROOT).filter((file) => toRepoPath(file).endsWith("_repo.rs"));
    const fnRe = /(?:^|\n)\s*pub(?:\(crate\))?\s+(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)/g;
    for (const file of files) {
        const repoPath = toRepoPath(file);
        const owner = repoPath.split("/").pop()?.replace(/\.rs$/, "") ?? "";
        const source = readFileSync(file, "utf8");
        for (const match of source.matchAll(fnRe)) {
            const name = match[1];
            if (name && !fnToOwner.has(name)) {
                fnToOwner.set(name, owner);
            }
        }
    }
    return fnToOwner;
}
function collectBraceList(code, braceStart) {
    let depth = 0;
    let i = braceStart;
    while (i < code.length) {
        if (code[i] === "{") {
            depth += 1;
        }
        else if (code[i] === "}") {
            depth -= 1;
            if (depth === 0) {
                return { text: code.slice(braceStart + 1, i), end: i + 1 };
            }
        }
        i += 1;
    }
    return { text: "", end: braceStart };
}
export function scanWideRepoFnHits(repoPath, source, fnToOwner) {
    const code = stripRustCommentsAndStrings(source);
    const hits = [];
    const seen = new Set();
    const addHit = (index, name, kind) => {
        const owner = fnToOwner.get(name);
        if (!owner) {
            return;
        }
        const key = `${index}:${name}:${kind}`;
        if (seen.has(key)) {
            return;
        }
        seen.add(key);
        hits.push({
            file: repoPath,
            line: lineNumberAt(source, index),
            name,
            owner,
            kind,
        });
    };
    const useRe = /use\s+crate::db\s*::/g;
    let useMatch;
    while ((useMatch = useRe.exec(code)) !== null) {
        let i = useRe.lastIndex;
        while (i < code.length && /\s/.test(code[i] ?? "")) {
            i += 1;
        }
        if (code[i] === "{") {
            const { text, end } = collectBraceList(code, i);
            useRe.lastIndex = end;
            const identRe = /[A-Za-z_][A-Za-z0-9_]*/g;
            let identMatch;
            while ((identMatch = identRe.exec(text)) !== null) {
                const ident = identMatch[0];
                if (ident === "self" || ident === "super" || ident === "crate" || ident === "as") {
                    continue;
                }
                if (fnToOwner.has(ident)) {
                    addHit(useMatch.index + identMatch.index, ident, "use-list");
                }
            }
            continue;
        }
        const rest = code.slice(i);
        const single = rest.match(/^([A-Za-z_][A-Za-z0-9_]*)/);
        if (!single?.[1] || single[1] === "repos") {
            continue;
        }
        if (fnToOwner.has(single[1])) {
            addHit(i, single[1], "use-path");
        }
    }
    const cratePathRe = /crate::db::([A-Za-z_][A-Za-z0-9_]*)/g;
    let crateMatch;
    while ((crateMatch = cratePathRe.exec(code)) !== null) {
        const ident = crateMatch[1];
        if (!ident || ident === "repos") {
            continue;
        }
        const prefix = code.slice(Math.max(0, crateMatch.index - 12), crateMatch.index);
        if (/\b(?:pub\s+)?use\s+$/.test(prefix)) {
            continue;
        }
        addHit(crateMatch.index, ident, "crate-path");
    }
    const dbPathRe = /db::([A-Za-z_][A-Za-z0-9_]*)/g;
    let dbMatch;
    while ((dbMatch = dbPathRe.exec(code)) !== null) {
        const prev = dbMatch.index === 0 ? "" : code[dbMatch.index - 1];
        if (prev === ":" || /[A-Za-z0-9_]/.test(prev ?? "")) {
            continue;
        }
        addHit(dbMatch.index, dbMatch[1] ?? "", "db-module");
    }
    hits.sort((a, b) => a.line - b.line || a.name.localeCompare(b.name) || a.kind.localeCompare(b.kind));
    return hits;
}
export function scanServicesCommandsHits(repoPath, source) {
    const code = stripRustCommentsAndStrings(source);
    const hits = [];
    const re = /crate::commands\b|commands::APP_USER_AGENT\b/g;
    let match;
    while ((match = re.exec(code)) !== null) {
        hits.push({
            file: repoPath,
            line: lineNumberAt(source, match.index),
            text: match[0],
        });
    }
    return hits;
}
export function formatHits(hits) {
    if (hits.length === 0) {
        return "(none)";
    }
    return hits
        .map((hit) => `${hit.file}:${hit.line} ${hit.text ?? hit.name ?? ""}`.trim())
        .join("\n");
}
export function scanRustBoundaries() {
    const fnToOwner = loadRepoFunctions();
    const servicesCommandsHits = [];
    const scanFiles = (roots) => roots.flatMap((root) => walkRsFiles(join(REPO_ROOT, ...root.split("/"))));
    for (const file of scanFiles(SCAN_ROOTS.servicesCommands)) {
        const repoPath = toRepoPath(file);
        if (isAllowlistedTestFile(repoPath)) {
            continue;
        }
        servicesCommandsHits.push(...scanServicesCommandsHits(repoPath, readFileSync(file, "utf8")));
    }
    const migrationHits = [];
    const historicalHits = [];
    for (const file of scanFiles(SCAN_ROOTS.wideRepoFns)) {
        const repoPath = toRepoPath(file);
        if (isAllowlistedTestFile(repoPath) || isFacadeOrOwnerPath(repoPath)) {
            continue;
        }
        const hits = scanWideRepoFnHits(repoPath, readFileSync(file, "utf8"), fnToOwner);
        if (inMigrationTree(repoPath)) {
            migrationHits.push(...hits);
        }
        else {
            historicalHits.push(...hits);
        }
    }
    return {
        repoFunctionCount: fnToOwner.size,
        servicesCommandsHits,
        migrationHits,
        historicalHits,
    };
}
