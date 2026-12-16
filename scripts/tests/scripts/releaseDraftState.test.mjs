import { describe, expect, it } from "../lib/test-helpers.mjs";
const artifactModule = await import("../../release/release-artifacts.mjs");
const stateModule = await import("../../release/release-draft-state.mjs");
const { expectedReleaseAssets } = artifactModule;
const { validateReleaseState } = stateModule;
function fixture(draft = true) {
    return {
        id: 42,
        draft,
        tag_name: "v1.2.3",
        target_commitish: "main",
        assets: [...expectedReleaseAssets("1.2.3"), "SHA256SUMS"].map((name) => ({ name, size: 10 })),
    };
}
describe("release draft API state", () => {
    it("accepts complete draft and public states", () => {
        expect(validateReleaseState(fixture(), { tag: "v1.2.3", version: "1.2.3" }))
            .toBe(42);
        expect(validateReleaseState(fixture(false), {
            tag: "v1.2.3",
            version: "1.2.3",
            expectDraft: false,
        })).toBe(42);
    });
    it("rejects public state before publish and wrong tag or inventory", () => {
        expect(() => validateReleaseState(fixture(false), { tag: "v1.2.3", version: "1.2.3" })).toThrow(/draft state mismatch/);
        const wrongTag = fixture();
        wrongTag.tag_name = "v9.9.9";
        expect(() => validateReleaseState(wrongTag, { tag: "v1.2.3", version: "1.2.3" })).toThrow(/tag mismatch/);
        const emptyAsset = fixture();
        emptyAsset.assets[0].size = 0;
        expect(() => validateReleaseState(emptyAsset, { tag: "v1.2.3", version: "1.2.3" })).toThrow(/empty asset/);
    });
});
