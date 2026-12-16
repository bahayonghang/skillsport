import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "../lib/test-helpers.mjs";
import { FACADE_AND_OWNER_EXCLUSIONS, MIGRATION_TREES, REPO_ROOT, SCAN_ROOTS, TEST_FILE_ALLOWLIST, formatHits, scanRustBoundaries, } from "./rustBoundaryScan.mjs";
/**
 * Historical production `crate::db::<repo_fn>` / `db::<repo_fn>` hits outside
 * the three migration trees. Measured 2026-09-03; do not replace with the
 * audit's file-count "87".
 */
const HISTORICAL_WIDE_REPO_FN_BASELINE = 388;
describe("rust boundary contract", () => {
    const scan = scanRustBoundaries();
    it("records fixed scan roots, exclusions, and per-file hits", () => {
        expect(SCAN_ROOTS).toEqual({
            servicesCommands: [
                "crates/skillport-core/src/services",
            ],
            wideRepoFns: ["crates/skillport-core/src"],
            repoFunctionOwners: "crates/skillport-core/src/db/repos/*_repo.rs",
        });
        expect([...MIGRATION_TREES]).toEqual([
            "crates/skillport-core/src/services/central_updates",
            "crates/skillport-core/src/services/skills_cli",
            "crates/skillport-core/src/services/installation",
        ]);
        expect(TEST_FILE_ALLOWLIST.directorySegments).toEqual(["tests"]);
        expect(TEST_FILE_ALLOWLIST.exactBasenames).toEqual(["tests.rs"]);
        expect(TEST_FILE_ALLOWLIST.basenameSuffixes).toEqual(["_tests.rs"]);
        expect(TEST_FILE_ALLOWLIST.basenamePrefixes).toEqual(["test_"]);
        expect([...FACADE_AND_OWNER_EXCLUSIONS]).toEqual([
            "crates/skillport-core/src/db/mod.rs",
            "crates/skillport-core/src/db/repos/**",
        ]);
        expect(scan.repoFunctionCount).toBeGreaterThan(0);
    });
    it("keeps production services off crate::commands", () => {
        expect(scan.servicesCommandsHits, formatHits(scan.servicesCommandsHits)).toEqual([]);
    });
    it("routes the three service trees through db::repos owners", () => {
        expect(scan.migrationHits, formatHits(scan.migrationHits)).toEqual([]);
    });
    it("does not grow historical wide repository function calls", () => {
        expect(scan.historicalHits.length, `baseline ${HISTORICAL_WIDE_REPO_FN_BASELINE}; current ${scan.historicalHits.length}\n${formatHits(scan.historicalHits)}`).toBeLessThanOrEqual(HISTORICAL_WIDE_REPO_FN_BASELINE);
    });
    it("keeps the journaled Central upsert internals crate-private", () => {
        // Shells reach Central content writes only through core operations and
        // their Central mutation lock path, never the journaled upserts directly.
        const source = readFileSync(join(REPO_ROOT, "crates/skillport-core/src/services/central_updates/mod.rs"), "utf8");
        const publicUses = [...source.matchAll(/^pub use [^;]*;/gms)].map((match) => match[0]);
        expect(publicUses.filter((statement) => /journaled_|BundleContentUpsert/.test(statement))).toEqual([]);
        expect(source).toMatch(/^pub\(crate\) use core::\{/m);
    });
});
