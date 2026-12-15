# Desktop release process

SkillPort desktop releases are built, validated, and atomically published by the
canonical `Release Desktop` workflow at `.github/workflows/release-desktop.yml`.

## Canonical workflow

- Trigger: push an existing `v<semver>` tag for publish, or manually select `rehearsal` with an exact 40-character `rehearsal_ref` on `origin/main`.
- The reusable `just-ci` and all builds use the frozen SHA. For a rehearsal, select
  the `main` workflow and a commit already on `origin/main`.
- Release body source: `scripts/release/prepare-release-body.mjs`.
- Updater metadata source: `scripts/release/generate-latest-json.mjs`.
- Required Windows updater secrets:
  - `TAURI_UPDATER_PUBLIC_KEY`
  - `TAURI_SIGNING_PRIVATE_KEY`
  - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`

Do not add another release workflow for the same desktop assets. If the release
flow changes, update `release-desktop.yml` and these scripts together so Windows
signing and `latest.json` stay in sync.

## Release checklist

1. Bump `package.json`.
2. Run `node scripts/check/sync-version.mjs`.
3. Verify the version fields in:
   - `package.json`
   - `Cargo.toml` and `Cargo.lock`
   - `Cargo.toml` (`[workspace.package] version`)
   - `Cargo.lock`
4. Add release notes at `release-notes/<version>.md`, or a series fallback at
   `release-notes/<major>.<minor>.md`.
5. Run the local gates:
   - `pnpm typecheck`
   - `pnpm lint`
   - `pnpm test`
   - `pnpm sizecheck`
   - `cargo test --workspace --exclude skillport-desktop --locked` and `cargo test -p skillport-desktop --locked`
   - `cargo clippy --workspace --exclude skillport-desktop --all-targets --locked -- -D warnings` and `cargo clippy -p skillport-desktop --all-targets --locked -- -D warnings`
6. Merge the candidate to `main` through the reviewed promotion PR. Run manual
   `rehearsal` on that exact SHA. It retains the validated set and evidence for
   14 days without creating or modifying a GitHub Release.
7. Authenticode and the Tauri updater `.sig` are separate checks. Windows files are Authenticode-signed first, then the final NSIS bytes are signed and verified with the updater key. An updater `.sig` never proves Windows Authenticode.
8. Stop before publishing 2.x while the Tauri shell is present. The resolver
   requires the GPUI desktop and CLI in locked workspace metadata and checks
   all package versions. The cutover and real upgrade test require maintainer
   acceptance. The following steps apply only after cutover and authorization.
9. Create `v<version>` at that `main` commit and push the tag. For a retry,
   manually dispatch `Release Desktop` with the same existing tag.
10. Wait for frozen-context validation, reusable CI, every required platform
   build. The workflow verifies the complete artifact inventory, updater
   signature, metadata, and `SHA256SUMS` before creating or reusing a draft.
11. Confirm the atomically published release contains:
   - `latest.json`
   - `skillport_<version>_windows_x64_nsis.exe`
   - `skillport_<version>_windows_x64_nsis.exe.sig`
   - Windows MSI / ZIP assets
   - macOS universal DMG, ZIP and tar.gz, Linux x64 DEB, RPM and AppImage
   - optional Linux arm64 DEB, RPM and AppImage as a complete set
   - `SHA256SUMS`
12. Fetch
    `https://github.com/bahayonghang/skillsport/releases/latest/download/latest.json`
    and confirm it has the expected version, Windows URL, and signature.

If upload or post-upload verification fails, the release remains a private
draft. Fix the cause and rerun with the same tag; the workflow resets stale
draft assets before upload. Do not manually publish that draft before the fresh
download checksum verification succeeds. A public release with the same tag is
rejected rather than overwritten.

## Updater invariants

- Windows compiles the wrapped public key into `skillport-desktop`. The CLI
  builds separately. The workflow checks desktop Authenticode before packaging,
  then NSIS and MSI Authenticode before `npx @tauri-apps/cli signer sign`. Only
  the signer receives the private key. Generate `latest.json` last.
- Preflight verifies the five Windows SHA-256 digests, both Windows feed keys,
  the 25 MB NSIS budget and the final signature with `skillport-release-verifier`.
  The ZIP contains only the verified desktop. Both hosted installer tests
  compare the installed desktop and CLI hashes with the packaging inputs.
- Rehearsal may report `authenticode=not-configured`; publish fails closed unless
  Azure Artifact Signing produces timestamped valid Authenticode for EXE, NSIS,
  and MSI. Publish alone creates provenance attestations and verifies them after
  fresh download.
- The real previous-to-candidate updater smoke remains deferred until a staging
  feed is approved; follow [the staging runbook](updater-staging-runbook.md).
- For publish, the frozen SHA is the peeled tag commit. Draft
  creation happens only after all required predecessors succeed, and the sole
  public transition is the final `draft=false` API update.
- Built-in app updates are Windows x64 only until release metadata includes
  macOS and Linux platform entries.
- The `/releases/latest/download/latest.json` endpoint assumes the latest
  GitHub release is a desktop release that includes `latest.json`.

Last reviewed: 2026-12-12
