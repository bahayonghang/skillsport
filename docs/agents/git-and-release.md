# Git And Release

## Branches And Pull Requests

- `dev` is the permanent daily-development branch.
- For checkouts that still use the full Trellis task CLI, set an explicit PR base. Mini-trellis on this branch has no task CLI.

```text
python ./.trellis/scripts/task.py create "<title>" --base-branch dev
```

- `dev` accepts direct pushes; run `just ci` locally first, because pushes do not trigger the
  CI workflow. Force pushes and deletion stay blocked by the `dev-safety` ruleset.
- A short-lived task branch with a PR into `dev` is optional (useful for remote CI or review);
  it uses squash merge and the branch is deleted after merge.
- Only `main` requires a pull request.
- A `dev` to `main` promotion uses a merge commit. Refresh and verify the exact promotion merge
  SHA, then fast-forward `dev` to that SHA before writing Trellis bookkeeping or starting another
  task.
- Preserve `main` required `just-ci`, review, resolved-conversation, administrator, and
  no-force/no-delete protections. Show the target and read back actual values before changing
  remote rulesets or merge settings.

## 1.x Maintenance Line (`release/1.x`)

- `release/1.x` was cut from `dev@f5f35c1a` (1.1.3) on 2026-12-08, before `dev` moved to 2.0.0
  for the GPUI rewrite (`docs/specs/2.0-gpui/spec.md`). It is the only source of 1.x releases.
- It accepts only the 1.1.4 preference-bridge release, severe defects, and security fixes. Fix on
  `release/1.x` first; port to `dev` only when the 2.0 code still contains the defect.
- The release pipeline on `release/1.x` must accept tags reachable from `origin/release/1.x`
  instead of `origin/main`; change that on the branch itself as part of the 1.1.4 work.
- After 2.0.0 is published, publish any further 1.x release with `latest` disabled so the
  updater endpoint (`releases/latest/download/latest.json`) keeps pointing at 2.x.
- Maintenance ends three months after the 2.0.0 release; then the branch stays read-only.
- On `dev`, `release-context.mjs` refuses to publish a 2.x tag while the Tauri shell
  (`src-tauri/tauri.conf.json` or its Cargo manifest) still exists. GPUI rehearsal is
  allowed on an exact main SHA. Both paths validate desktop and CLI versions against
  the locked workspace, package metadata and any compatibility config.

## GPUI packaging and cutover

Build the binaries separately to keep Cargo features isolated. For an unsigned local
Windows check with the NSIS and WiX toolchains installed, use the smoke identity.

```text
cargo build -p skillport-desktop --release --locked
cargo build -p skillport-cli --release --locked
node scripts/release/build-windows-artifacts.mjs --identity packaging/windows/smoke-identity.json
```

See `packaging/windows/README.md` for tool versions and
the output directory. Release builds embed `TAURI_UPDATER_PUBLIC_KEY` at compile
time. Verify timestamped Authenticode for the desktop before packaging and for
NSIS and MSI afterwards. Sign only the final NSIS for updates, then generate
`latest.json` and record all five hashes. Preflight independently verifies the
signature with `skillport-release-verifier`. The 2.x NSIS budget is 25,000,000 bytes.

On Unix, build both binaries per architecture and use
`node scripts/release/build-unix-artifacts.mjs --platform macos` for Universal
DMG, ZIP and tar.gz or `--platform linux --arch x86_64` for DEB, RPM and AppImage
(optional complete arm64 set). Check the [release process](../reference/release-process.md).
An offline rehearsal does not establish signed delivery, a 1.1.4 upgrade (#124)
or a published 2.0.0 release (#126).

### Disposable Windows upgrade lab (#124)

Use a clean Windows 11 machine with WebView2 installed and outbound access disabled.
Both installers use the real product identity. Restore the clean image between NSIS
and MSI. Never install this kit on a personal profile or publish its artifacts.

Build the pinned 1.1.4 source separately with a lab-only Tauri config overlay
(`--config lab-config.json --ci --no-sign`). Disable updater artifact generation,
embed only the rehearsal public key and set the only updater endpoint to
`http://127.0.0.1:19124/latest.json`. Allow HTTP only in this local overlay.
Keep production configuration unchanged. The kit contains this overlay,
`LAB-ONLY-1.1.4-nsis.exe`, `LAB-ONLY-1.1.4-msi.msi`, the 1.x signature verifier
as `legacy-verifier.exe`, `skillport-release-verifier.exe`, and the five pinned
2.0.0 artifacts under `rehearsal/`. Check installer identity and provenance first.

Copy `scripts/perf/offline_upgrade.py` into the trusted kit. Run `python offline_upgrade.py seal`
once on the builder. Authenticate the transferred kit separately. From the kit run
`python offline_upgrade.py verify` to check hashes, both verifiers, substitution rejection
and the loopback responses. On the disposable machine run
`python offline_upgrade.py serve --disposable-machine`. Only the in-memory manifest
and verified NSIS are served. Stop with Ctrl+C.

Import a test skill named `skillport-lab-124`, create a platform link, set all five
bridge preferences in `docs/specs/2.0-gpui/spec.md` and restart 1.x to persist them.
Use only dummy credentials. Upgrade from the installed 1.x updater in both runs.
For each run place standalone, checkpointed test DB copies in the kit as
`before.sqlite` and `after.sqlite`. Run `python offline_upgrade.py compare --disposable-machine`
to check SQLite integrity, the test UID and the five preference values. Retain screenshots
of one install entry, shortcuts, protocol handling, preferences, Central, links and
dummy credential state. Never include secret values in evidence.

## Documentation And Release

- Keep local `just ci` checks aligned with GitHub Actions. CI is PR-targeted at `dev` or `main`;
  ordinary pushes do not trigger the workflow, so a direct push to `dev` relies on local `just ci`.
- Docs deployment runs only for a published release or an explicitly authorized canonical `main`
  manual run. A single Pages artifact goes through deploy and online smoke; do not restore a
  second deploy build or recreate the legacy `gh-pages` branch without approval.
- For release reviews, protect the Windows x64 artifact set: signed NSIS, matching updater `.sig`,
  `latest.json`, MSI, and ZIP. Authenticode validation happens before updater signing; signing
  metadata must be generated from the final NSIS.
- The GPUI release job signs the desktop before packaging. It verifies the portable ZIP
  against that executable, signs the installers and gives only the final NSIS signer
  the updater private key. As in 1.x, the CLI ships inside installers without a separate
  Authenticode step. The release-identity smoke compares both installed binaries to
  the original SHA-256 hashes. Staging can independently replay preflight and checksum
  verification on the validated artifacts. See [the runbook](../reference/updater-staging-runbook.md).

## Windows installer smoke and release-context toolchains

`release-context` pins Node from `package.json#engines.node` (`26.x`) and Rust from
`rust-toolchain.toml` (`1.100.0`) before resolver use:

checkout resolver → setup Node 26 → assert node 26.x → resolve-only checkout →
setup Rust 1.100.0 → assert rustc 1.100.0 → full resolver.

`windows-install-smoke` runs two isolated matrix cases (`nsis` and `msi`) with unique
`$RUNNER_TEMP` install roots. Each case uses `scripts/release/windows-installer-smoke.ps1`
for bounded install → verify unique installed `skillport.exe` → launch → stop → uninstall →
residue cleanup. Cleanup failure is an independent failure. Job `timeout-minutes` values
(15 for release-context, 20 for installer smoke) bound the outer wait; the helper owns
per-process 120s deadlines and process-tree kill. Stage logs are `{stage, outcome,
exitCode?, timedOut, cleanupOutcome}` plus digest/install root.

Every case launches the installed app with `SKILLPORT_DATA_DIR`, `HOME` and `USERPROFILE`
pointing at an empty directory beside the install root, and fails (`app-data-unchanged`) if the
real `~/.skillsmanage` file list changed. For the 2.0 GPUI artifacts
(`scripts/release/build-windows-artifacts.mjs`, see `packaging/windows/README.md`) pass
`-IdentityPath <packaging/windows/*.json>`. Before installation the helper checks the embedded
identity digest and installer metadata against the build inputs. Only 1.x installers use the
legacy invocation without `-IdentityPath`. The helper checks the uninstall entry, install-dir
key and protocol registration for the chosen identity, seeds a fake
`%LOCALAPPDATA%\<identifier>\EBWebView` that install must delete (its siblings stay), and checks
everything is unregistered after uninstall. The release identity
(`packaging/windows/skillport.json`) needs `-AllowReleaseIdentity` because it replaces an
installed SkillPort. On a developer machine run only `packaging/windows/smoke-identity.json`.
With isolated app data the GPUI shell skips production protocol repair. The helper verifies
that protected HKCU and HKLM registrations stay unchanged through launch and cleanup.

Authenticode on the installed exe follows `windows-signing.json` via the same policy as
`validateSigningState`: `authenticode=valid` requires Valid + signer + timestamp;
`authenticode=not-configured` must remain NotSigned and must not be reported as signed.
Publish still requires valid Authenticode through existing preflight. Installed-exe
Authenticode alone cannot prove the inner executable was signed before bundling.
The historic Tauri path and real user-machine compatibility remain **UNVERIFIED**. REL-001 and REL-002 are
**contract-wontfix** by the recorded 2026-09-03 scope decision; residual risk remains. They stay
closed and are not product-fixed. Reopening requires new authorization. See
`.trellis/tasks/archive/2026-09/09-02-engineering-audit-remediation/research/rel-001-002-wontfix-contract-2026-09-03.md`.
Do not edit historical reports or signing workflows to claim them fixed.

A controlled `windows-2022` NSIS/MSI rehearsal using final signed assets remains
**UNVERIFIED** until that remote run completes.

Remote writes, release publication, branch deletion, tag creation, and ruleset changes require
explicit user authorization and a final read-back of the affected ref or setting.
