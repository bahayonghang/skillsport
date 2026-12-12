# Windows updater staging runbook

## Offline artifact check

Select the `main` workflow, manual `rehearsal`, the exact 40-character
`rehearsal_ref` on `origin/main` and `run_updater_staging_smoke` (off by
default). After aggregation a fresh Windows runner downloads
`validated-desktop-release` and `windows-signing-evidence` from the same run.
The frozen verifier recomputes `SHA256SUMS`, checks both Windows entries in
`latest.json` and verifies the final NSIS signature without contacting a feed.
This job accepts no feed URL and performs no upgrade. Retain the workflow SHA,
validation summary, signing evidence and checksums.

## Approval gate

The real previous-to-candidate upgrade is a separate maintainer check (#124).
Obtain explicit approval for a private HTTPS staging feed, isolated Windows
runner, credentials, candidate SHA, previous version and rollback target.
Never use the public latest channel for an unpublished candidate. Do not create
a tag, GitHub Release, Azure resource, secret or environment as part of this runbook.

## Inputs and evidence

- Install the verified previous stable NSIS into an isolated directory.
- Host the candidate `latest.json`, final signed NSIS, updater `.sig`, and checksum on the approved HTTPS staging feed.
- Record the previous version, candidate frozen SHA, SHA256SUMS, Authenticode result, updater signature result, and staging URL.
- Use the manual `rehearsal` mode with the exact 40-character `rehearsal_ref`; leave `publish` unselected.

## Execution

1. Confirm the prior installer is Authenticode-valid and starts successfully.
2. Confirm candidate NSIS Authenticode, updater signature, `latest.json`, and checksum all verify against the staged bytes.
3. Start the prior application, request the update from the staging feed, and wait for the passive installer to finish.
4. Confirm the candidate version and executable path after restart, then retain install and updater logs as evidence.
5. Run the candidate uninstaller and verify the installation directory is removed.

## Rollback

Stop the staging run on any verification, launch, or version mismatch. Restore the saved previous installer and its known-good staging metadata; do not move the candidate tag, alter a public release, or rotate credentials. Record the failed step and preserve the candidate artifacts for diagnosis.
