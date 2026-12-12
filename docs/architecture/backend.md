# Shared core

`crates/skillport-core` is independent of GPUI and Tauri. Under `src/`, `operations/` exposes domain operations, `services/` implements business rules, `targets/` resolves transport, and `db/` owns SQLite. The GPUI task bridge and 1.x command adapters share these boundaries.

## AppState

`AppState` in `crates/skillport-core/src/state.rs` provides shared runtime state. Examples include the following fields.

| Field | Purpose |
| --- | --- |
| `db: DbPool` | Always-local sqlite pool for the user's machine |
| `targets: TargetRegistry` | Local, SSH and WSL target selection and remote pools |
| `ai_tag_jobs: AiTagJobRegistry` | Cooperative cancel flags for AI tagging tasks |

Resolve one `TargetContext` before starting target-scoped work. It binds the active target to its database, transport and log context. Never combine separate reads of `active_db()` and `active_target()` across a switch.

## Operations

GPUI models call `skillport_core::operations` through the bridge. `OperationRunner` applies the registry policies. The 1.x `src-tauri/src/commands/` adapters convert Tauri inputs before invoking the same operations.

| File | Domain |
| --- | --- |
| `bootstrap.rs` | Cold-start snapshot for the dashboard |
| `targets.rs` | Active target + SSH target CRUD |
| `logs.rs` | Operation Log list / get / clear / export + Runtime Log diagnostics |
| `scanner.rs` | On-demand `scan_all_skills` |
| `agents/` | Built-in and custom platform configuration |
| `linker.rs` | Install / uninstall / batch install |
| `skills.rs` | Skill detail / content / file tree / open in OS |
| `central_metadata.rs` | Repos, tags, AI tag suggestions |
| `central_updates.rs` | Remote update status + bulk apply |
| `collections.rs` | Collection CRUD + import / export |
| `settings.rs` | Preferences and protected credential operations |
| `projects.rs` | Project add / list / rename / pin / scan / install / uninstall / remove |
| `obsidian.rs` | Obsidian vault scan + source-only import |
| `github_import.rs` | Repo preview + import + raw fetch |
| `marketplace.rs` | Registries + cache + AI explanation |
| `portable_bundle.rs` | Portable `.skillport` bundle export, import preview and apply |

See the [1.x IPC dictionary](./ipc-commands.md) for the compatibility adapters.

## Services Layer

Services in `crates/skillport-core/src/services/` host business logic. Commands stay thin (parse arguments, call a service, format the response).

```text
services/
├── scanner/             Read SKILL.md frontmatter on disk
├── projects/            Project-level skill management (add / scan / install / uninstall)
├── obsidian/            Obsidian vault scan + source-only import
├── installation/        centralize / native / project / remote / batch
├── central_skills/      Canonical-store query / delete / file tree
├── github_import/       Archive download, preview workspace, raw HTTP
├── marketplace/         Registry sync + cache
└── ai_provider/         Claude + OpenAI-compatible streaming
```

The split lets each service own its tests under the same module. Larger services (installation, github_import) further decompose into purpose-named files instead of growing one big mod.rs.

## Targets

`targets/` abstracts execution between the local machine, SSH hosts, and WSL distributions:

| File | Role |
| --- | --- |
| `model.rs` | Persisted target rows + owned request-scoped `TargetContext` |
| `registry.rs` | Atomic target/DB context resolution + remote pool cache |
| `exec.rs` | Run commands locally or via `ssh` |
| `cred.rs` | Encrypted password storage |
| `askpass.rs` | Password helper used by ssh |
| `commands.rs` | Target operations supporting the adapters |

Command handlers freeze one `TargetContext` before asynchronous work and pass its explicit target/DB into services. Services do not reread ambient `AppState`; transport-specific execution is constructed from the frozen target.

## Persistence

`db/` is split into:

```text
db/
├── pool.rs             private pool factory: WAL + per-connection FK verification
├── types.rs            shared structs
├── schema/             frozen migration-1 legacy baseline grouped by domain
├── migrations.rs       path-aware open, preflight, orchestration
├── migrations/         backup/restore, version sources, focused tests
├── repos/              one repo per business object
├── seed.rs             agent registry seed
└── tests.rs            integration-style db tests
```

See [Data Model](./data-model.md) for the table layout.

Desktop, CLI and remote databases share the `open_database*` boundary. A pool only becomes available after migration, foreign-key checks and seeding.

## Logging and errors

Business operations write structured rows to `operation_logs`. Runtime diagnostics use bounded daily files. Core operations return reviewed codes and safe messages. Desktop localization must never display raw errors. See [Runtime observability](./runtime-observability.md).
