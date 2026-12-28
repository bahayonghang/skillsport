# Security And Shared State

These rules apply when a change crosses the desktop app, the shared Central directory, persistence,
or the `skillport-cli` compatibility boundary.

## Central And Persistence

- Keep database schema, skill `uid` semantics, reference resolution, import/install services, and
  Central file mutations compatible across all entry points. Cover GPUI, the CLI and the remaining
  1.x command adapters.
- Put shared behavior in Rust services/repositories, use backward-compatible migrations, and do
  not regenerate persisted `uid` values.
- Reuse the existing Central mutation lock and installation/linker path, especially
  `ensure_centralized`. A Central migration retains target-only skills and does not delete the old
  directory.
- A targeted retry must identify the original operation under the Central lock **before**
  invoking recovery. A skill ID is not authorization to recover a later update or deletion.
  Check all affected trees, marker and copy ownership before changing any of them. Retain
  conflicting evidence. After commit, finish only missing copies or cleanup, never a new swap.
- Windows Local file-use queries are opt-in and read-only. Resolve the failed swap from its
  live session, UID, source, journal, marker and controlled root. Reject reparse hops before
  traversal. Verify both live tree fingerprints before looking up handles.
  Never accept a path or PID from the UI or probe a same-named local directory
  for another target. Process observations belong only to the open view, never to logs,
  snapshots, the clipboard, telemetry, persistent state or exports.

## Credentials And Portable State

- Store GitHub PATs, AI API keys, SSH passwords, and private keys behind `SecretStore`.
- Prefer the operating-system credential store; on Windows the local fallback must be DPAPI
  protected. If protected persistence is unavailable, keep the secret in the current session only.
- Delete legacy plaintext only after protected storage write and read-back succeed.
- Keep logs, errors, telemetry, SQLite, and portable state exports redacted.

## Filesystem And Updater Boundaries

- Route heavy synchronous filesystem work in async Rust through the repository's blocking-FS
  wrapper; preserve progress/event emission on the async side.
- Windows updater `.sig` proves updater-key matching only; it does not replace Authenticode.
  Delivery order is Authenticode for EXE/NSIS/MSI, timestamp verification, signature generation
  from final NSIS, then metadata/checksum generation.
