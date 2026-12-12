# Runtime Observability

Runtime observability is the diagnostic layer behind the `/logs` console. It keeps user operation history and developer diagnostics separate so each layer can use the storage, retention, and privacy policy that matches its purpose.

## ADR: Two log layers

**Status:** accepted

**Decision:** SkillPort uses a two-layer log model:

- **Operation Log** stays in SQLite (`operation_logs`). It records user-visible actions such as installs, uninstalls, scans, settings changes, target switches, imports, and exports.
- **Runtime Log** records diagnostics in bounded daily `skillport-YYYY-MM-DD.log` files. Legacy renderer diagnostics apply only to 1.x.

These layers meet in the Observability Console UI, but they do not share storage or lifecycle rules.

## Command policy and correlation

`crates/skillport-core/src/ipc_registry.rs` assigns each registered operation its policy. `OperationRunner` applies the policy for the GPUI task bridge and 1.x adapters. The [1.x command dictionary](./ipc-commands.md) documents the compatibility mapping. Match the operation and runtime evidence by correlation ID.

## Why SQLite for Operation Log

Operation Log entries are long-lived product data. They need structured filters, stable pagination, target/category/action fields, and user-facing export semantics. SQLite also keeps them close to other local-first metadata in `~/.skillsmanage/db.sqlite`.

Keeping Operation Log in SQLite avoids treating diagnostic noise as audit history. It also preserves the existing `operation_logs` table contract for list, detail, clear, and export commands.

## Why files for Runtime Log

Runtime Log entries are short-lived diagnostic traces. File logging is a better fit because:

- the Rust backend can write tracing output before the database or UI is ready;
- diagnostics can be appended without schema migrations,
- daily files are easy to inspect, copy, redact, export, and delete;
- retention can be bounded by deleting matching files older than 14 days.

Only approved daily log names can be listed, read, exported or deleted. Arbitrary paths are rejected.

## Observability Console contract

`/logs` is a two-mode console:

| Mode      | Source                                 | Main use                            | Clear semantics                                                |
| --------- | -------------------------------------- | ----------------------------------- | -------------------------------------------------------------- |
| Operation | SQLite `operation_logs`                | User action history and audit trail | Existing manual Operation Log clear flow                       |
| Runtime   | Daily `skillport-YYYY-MM-DD.log` files | Runtime diagnostics        | Delete selected matching runtime file or bounded runtime files |

The Runtime mode supports file selection, query / level / source / operation-ID / event-source filters, tail reads, safe
line details, copy, export, and clear confirmation. Runtime lines pass through the same fail-closed redaction policy before
disk persistence and again on read/export, including lines assembled from multiple writer fragments. If a writer flushes
an incomplete line, the sink persists only a redaction marker and discards that line's continuation through the next
newline, so separate flushes cannot reassemble a secret on disk.

Operation detail opens as a centered, compact, viewport-safe dialog. The primary view uses localized status, reviewed
reason, next action, safe diagnostic keys and bounded failure items; safe structured details remain collapsed. A valid
correlation UUID can jump to matching Runtime evidence. Runtime evidence can jump back to the exact Operation row.

## Privacy and retention

New events are safe by construction: codes, categories, actions, phases, statuses and sources come from controlled sets;
dynamic values are limited to validated UUID/logical IDs, numbers and booleans. Passwords, tokens, PATs, API keys, SSH
credentials, host/user values, paths, URLs, refs/SHAs, commands/environment, output, stacks and raw source errors are not
log inputs. Pre-persistence redaction is a final sink guard; read/export redaction remains a compatibility defense for
historical files, not permission to construct raw events.

Runtime Log has stricter lifecycle limits:

- startup cleanup removes runtime files older than 14 days;
- manual clear only touches whitelisted runtime log file names;
- Runtime Log deliberately does not proxy all `console.*` output to avoid noisy and private captures.

## Troubleshooting workflow

1. Start from the failed Operation row and copy its correlation UUID.
2. Open the matching runtime evidence and check its source.
3. Use the reviewed code, phase and retryable flag to decide the next action; do not infer from raw JSON.
4. If no Operation row is expected for a read/preview, filter Runtime directly by the returned correlation UUID.
5. A `started` row after abnormal termination becomes `interrupted` during the next one-time startup audit sweep.

Last reviewed: 2026-08-27
