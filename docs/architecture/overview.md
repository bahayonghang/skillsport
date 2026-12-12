# Architecture overview

SkillPort 2.0 is a native Rust desktop application. The GPUI app and local CLI share a UI-independent Rust core. Only the 1.x compatibility shell uses React and Tauri.

## From an action to storage

1. A page sends the action to its domain model. The model captures the target and starts work through the desktop task bridge.
2. A core operation resolves a request-scoped target and database. `OperationRunner` applies the logging and error policy.
3. Services coordinate repositories, files and local, SSH or WSL transport. Central writes share a cross-process lock with the CLI.
4. `EventSink` carries progress back to the shell. The model checks that the result still belongs to this request before updating the view.

## Source layout

| Package | Responsibility |
| --- | --- |
| `crates/skillport-desktop` | [GPUI desktop](./frontend.md), native integration and updates |
| `crates/skillport-core` | [Operations and services](./backend.md), persistence and target identity |
| `crates/skillport-cli` | [Local CLI](../reference/skillport-cli.md) |
| `src/` and `src-tauri/` | Shared inputs and [1.x compatibility IPC](./ipc-commands.md) |

## Canonical data path

The default private library is `~/.skillsmanage/skills/`. Universal Agents share `~/.agents/skills/`. Installation makes selected skills available there. See the [installation engine](./installation-engine.md) and [data model](./data-model.md).

SkillPort keeps the credentials it manages in `SecretStore`, outside SQLite. [Portable bundles](../reference/state-import-export.md) exclude those entries but copy skill files unchanged. Check the files for secrets before sharing a bundle.
