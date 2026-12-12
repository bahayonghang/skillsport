// Product identity for the Windows installers (spec §6.3, ticket W3-01).
//
// packaging/windows/skillport.json is the release identity. Its values are
// the 1.x ones (src-tauri/tauri.conf.json), so the 2.0 NSIS installer uses the
// 1.x install directory, uninstall key, protocol key and shortcuts, and the
// MSI keeps the 1.x upgrade code: 2.0 replaces 1.x in place.
//
// Any other identity is a test identity. It must differ from the release in
// every field that names something on the machine, otherwise installing it
// would overwrite or uninstall the installed SkillPort. packaging/windows/
// smoke-identity.json is the one the local installer smoke uses.
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(SCRIPT_DIR, "..", "..");
export const PACKAGING_DIR = path.join(REPO_ROOT, "packaging", "windows");
export const RELEASE_IDENTITY_PATH = path.join(PACKAGING_DIR, "skillport.json");
export const SMOKE_IDENTITY_PATH = path.join(PACKAGING_DIR, "smoke-identity.json");

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const SCHEME = /^[a-z][a-z0-9+.-]*$/;

/** The fields that name machine state: install dir, keys, MSI, artifacts. */
const COLLISION_FIELDS = Object.freeze({
  productName: (identity) => [identity.productName],
  identifier: (identity) => [identity.identifier],
  artifactPrefix: (identity) => [identity.artifactPrefix],
  deepLinkSchemes: (identity) => identity.deepLinkSchemes ?? [],
  upgradeCode: (identity) => [identity.wix?.upgradeCode],
});

const normalize = (value) => String(value ?? "").trim().toLowerCase();

function sortedJson(value) {
  if (Array.isArray(value)) return value.map(sortedJson);
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.keys(value)
        .sort()
        .map((key) => [key, sortedJson(value[key])]),
    );
  }
  return value;
}

/** Shape checks every identity has to pass before anything is rendered. */
export function validateIdentity(identity) {
  const required = ["productName", "identifier", "publisher", "mainBinaryName", "artifactPrefix", "icon"];
  for (const field of required) {
    if (typeof identity[field] !== "string" || identity[field].trim() === "") {
      throw new Error(`identity.${field} must be a non-empty string`);
    }
  }
  if (!Array.isArray(identity.deepLinkSchemes) || identity.deepLinkSchemes.length === 0) {
    throw new Error("identity.deepLinkSchemes must list at least one scheme");
  }
  for (const scheme of identity.deepLinkSchemes) {
    if (!SCHEME.test(scheme)) throw new Error(`invalid deep-link scheme: ${scheme}`);
  }
  if (!UUID.test(identity.wix?.upgradeCode ?? "")) {
    throw new Error("identity.wix.upgradeCode must be a UUID");
  }
  if (identity.wix.language !== "en-US") {
    throw new Error("identity.wix.language: only en-US is packaged");
  }
  // The installer hook deletes $LOCALAPPDATA\<identifier>\EBWebView, which is
  // the user's folder only in a per-user install.
  if (identity.nsis?.installMode !== "currentUser") {
    throw new Error("identity.nsis.installMode must be currentUser (the 1.x mode)");
  }
  return identity;
}

/**
 * "release" when `candidate` is the release identity exactly, "test" when it
 * shares none of the machine-state names with it. Anything in between throws.
 */
export function classifyIdentity(candidate, release) {
  if (JSON.stringify(sortedJson(candidate)) === JSON.stringify(sortedJson(release))) return "release";
  const collisions = Object.entries(COLLISION_FIELDS)
    .filter(([, values]) => {
      const releaseValues = new Set(values(release).map(normalize));
      return values(candidate).some((value) => releaseValues.has(normalize(value)));
    })
    .map(([field]) => field);
  if (collisions.length === 0) return "test";
  if (collisions.length === Object.keys(COLLISION_FIELDS).length) {
    throw new Error(
      "identity uses the release identity names but differs from packaging/windows/skillport.json; edit the release identity file instead",
    );
  }
  throw new Error(
    `identity mixes test values with release values (${collisions.join(", ")}); a test identity must differ in every machine-state name`,
  );
}

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

/** Load, validate and classify an identity file. */
export function loadIdentity(file = RELEASE_IDENTITY_PATH) {
  const release = validateIdentity(readJson(RELEASE_IDENTITY_PATH));
  const identity = validateIdentity(readJson(file));
  const kind = classifyIdentity(identity, release);
  // Bind the installer to its inputs before signing. Include neither the local
  // file path nor whitespace so a copied identity still matches.
  const identitySha256 = createHash("sha256").update(JSON.stringify(sortedJson(identity))).digest("hex");
  return { ...identity, identitySha256, kind, path: path.resolve(file) };
}

// The PowerShell preflight uses exactly the build's validation and classification.
if (import.meta.main) {
  try {
    console.log(JSON.stringify(loadIdentity(process.argv[2])));
  } catch {
    console.error("Windows packaging identity is missing, invalid, or mixes release and test values.");
    process.exitCode = 1;
  }
}
