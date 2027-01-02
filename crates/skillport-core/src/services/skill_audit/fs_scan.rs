//! Blocking filesystem scanner, entry inspection, ownership guards, and
//! global instruction file reader (TKR-03, TKR-11, TKR-13).

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use super::disk::{
    canonical_mount_key, compute_directory_content_sha256, is_regular_skill_md,
    measure_directory_disk, root_has_symlink_ancestor, CentralIndex,
};
use super::host_config::{
    load_host_overrides, normalize_identity, normalize_path_key, HostOverrides,
};
use super::optimize_types::RepairableCentralPreview;
use super::roots::{build_agent_scan_specs, build_project_scan_specs, AgentScanSpec};
use super::skill_doc::{inspect_skill_md, scan_global_instructions};
use super::types::{
    AuditEnvironmentConfig, AuditGlobalInstruction, AuditIssueKind, AuditLinkType, AuditOptions,
    AuditSkillItem, AuditSourceKind, AuditWarning, BrokenLinkKind, SkillOwnership, SkillVisibility,
    UsageCoverage, HEAVY_DISK_BYTES,
};
use super::usage_map::DbAuditContext;
use crate::paths::{is_skill_operation_dir, UNIVERSAL_AGENTS_DIR_NAME};
use crate::services::installation::directory_link::{
    inspect_link_kind_and_target, is_reparse_or_symlink,
};
use crate::services::skills_cli::{
    classify_local_path_origin, is_mapped_agent_lock_copy, load_cli_lock_ownership,
    skills_cli_lock_path_from_env, CliLockOwnership, LinkOrigin,
};

struct ScanCtx<'a> {
    spec: &'a AgentScanSpec,
    source_kind: AuditSourceKind,
    root_path: &'a Path,
    root_is_alias: bool,
    universal_dir: &'a Path,
    lock_ownership: &'a CliLockOwnership,
    host_overrides: &'a HostOverrides,
    db_ctx: &'a DbAuditContext,
}

fn is_entry_cli_locked(ctx: &ScanCtx<'_>, entry_path: &Path) -> bool {
    !ctx.spec.is_project
        && (classify_local_path_origin(entry_path, ctx.universal_dir, ctx.lock_ownership)
            == LinkOrigin::SkillsCli
            || is_mapped_agent_lock_copy(
                entry_path,
                ctx.universal_dir,
                &ctx.spec.agent_id,
                ctx.lock_ownership,
            ))
}

pub(crate) struct RawScanOutput {
    pub scanned_roots: usize,
    pub specs: Vec<AgentScanSpec>,
    pub active_roots_by_agent: BTreeMap<String, Vec<String>>,
    pub items_by_agent: BTreeMap<String, Vec<AuditSkillItem>>,
    pub global_instructions: Vec<AuditGlobalInstruction>,
    pub warnings: Vec<AuditWarning>,
}

pub(crate) fn scan_filesystem_snapshot(
    env: &AuditEnvironmentConfig,
    options: &AuditOptions,
    db_ctx: &DbAuditContext,
) -> RawScanOutput {
    let mut warnings = Vec::new();
    let host_overrides = load_host_overrides(&env.home_dir, &mut warnings);
    let lock_path = skills_cli_lock_path_from_env(env.xdg_state_home.as_deref(), &env.home_dir);
    let lock_ownership = load_lock_with_warnings(&lock_path, &mut warnings);
    let universal_dir = env.universal_skills_dir();
    let central_dir = env.central_skills_dir();
    let mut central_index = CentralIndex::build(&central_dir, &db_ctx.central_ids_by_norm);

    let mut specs = build_agent_scan_specs(
        &env.home_dir,
        &db_ctx.agents,
        &host_overrides,
        &mut warnings,
    );
    if options.include_projects {
        specs.extend(build_project_scan_specs(&db_ctx.projects));
    }
    if !options.agent_filter.is_empty() {
        let allowed: HashSet<String> = options
            .agent_filter
            .iter()
            .map(|a| normalize_identity(a))
            .collect();
        specs.retain(|spec| allowed.contains(&normalize_identity(&spec.agent_id)));
    }

    let mut scanned_roots = 0usize;
    let mut active_roots_by_agent: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut items_by_agent: BTreeMap<String, Vec<AuditSkillItem>> = BTreeMap::new();

    for spec in &specs {
        let mut seen_physical_in_agent: HashSet<String> = HashSet::new();
        let mut agent_items: Vec<AuditSkillItem> = Vec::new();
        let mut active_roots: Vec<String> = Vec::new();

        for root_spec in &spec.roots {
            if let Some(filter) = options.source_filter {
                if root_spec.source_kind != filter {
                    continue;
                }
            }
            scanned_roots += 1;
            if !root_spec.path.exists() || !root_spec.path.is_dir() {
                continue;
            }
            let root_is_alias =
                !spec.is_project && root_has_symlink_ancestor(&root_spec.path, &env.home_dir);
            active_roots.push(root_spec.path.to_string_lossy().into_owned());

            let entries = match std::fs::read_dir(&root_spec.path) {
                Ok(it) => it,
                Err(err) => {
                    warnings.push(AuditWarning {
                        source: root_spec.path.to_string_lossy().into_owned(),
                        code: "root_read_failed".to_string(),
                        message: format!("Failed to read skill root directory: {err}"),
                    });
                    continue;
                }
            };

            let mut dir_entries = Vec::new();
            for entry_res in entries {
                match entry_res {
                    Ok(e) => dir_entries.push(e),
                    Err(err) => warnings.push(AuditWarning {
                        source: root_spec.path.to_string_lossy().into_owned(),
                        code: "entry_read_failed".to_string(),
                        message: format!("Failed to read directory entry: {err}"),
                    }),
                }
            }
            dir_entries.sort_by(|a, b| {
                a.file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.file_name().to_string_lossy().to_lowercase())
            });

            let scan_ctx = ScanCtx {
                spec,
                source_kind: root_spec.source_kind,
                root_path: &root_spec.path,
                root_is_alias,
                universal_dir: &universal_dir,
                lock_ownership: &lock_ownership,
                host_overrides: &host_overrides,
                db_ctx,
            };

            for entry in dir_entries {
                let slug = entry.file_name().to_string_lossy().into_owned();
                let entry_path = entry.path();
                if slug.starts_with('.') || is_skill_operation_dir(&entry_path) {
                    continue;
                }
                let meta = match std::fs::symlink_metadata(&entry_path) {
                    Ok(m) => m,
                    Err(err) => {
                        warnings.push(AuditWarning {
                            source: entry_path.to_string_lossy().into_owned(),
                            code: "entry_meta_failed".to_string(),
                            message: format!("Failed to read entry metadata: {err}"),
                        });
                        agent_items.push(build_unreadable_item(
                            spec,
                            root_spec.source_kind,
                            &root_spec.path,
                            &entry_path,
                            &slug,
                            format!("Unreadable entry metadata: {err}"),
                        ));
                        continue;
                    }
                };
                if !meta.is_dir() && !is_reparse_or_symlink(&meta) {
                    continue;
                }

                let item = inspect_skill_entry(
                    &entry_path,
                    &slug,
                    &meta,
                    &scan_ctx,
                    &mut central_index,
                    &mut warnings,
                );

                if let Some(pk) = item.physical_key.as_deref() {
                    if !seen_physical_in_agent.insert(pk.to_string()) {
                        continue;
                    }
                }
                agent_items.push(item);
            }
        }

        if active_roots.is_empty() && agent_items.is_empty() {
            continue;
        }
        active_roots_by_agent.insert(spec.agent_id.clone(), active_roots);
        items_by_agent.insert(spec.agent_id.clone(), agent_items);
    }

    let global_instructions = scan_global_instructions(&env.home_dir, &mut warnings);

    RawScanOutput {
        scanned_roots,
        specs,
        active_roots_by_agent,
        items_by_agent,
        global_instructions,
        warnings,
    }
}

fn load_lock_with_warnings(lock_path: &Path, warnings: &mut Vec<AuditWarning>) -> CliLockOwnership {
    if !lock_path.exists() {
        return CliLockOwnership::default();
    }
    let lock_source = format!("{UNIVERSAL_AGENTS_DIR_NAME}/.skill-lock.json");
    if let Ok(raw) = std::fs::read_to_string(lock_path) {
        if serde_json::from_str::<serde_json::Value>(&raw).is_err() {
            warnings.push(AuditWarning {
                source: lock_source,
                code: "skill_lock_parse_failed".to_string(),
                message: "Failed to parse Skills CLI .skill-lock.json".to_string(),
            });
            return CliLockOwnership::default();
        }
    }
    match load_cli_lock_ownership(lock_path) {
        Ok(lock) => lock,
        Err(err) => {
            warnings.push(AuditWarning {
                source: lock_source,
                code: "skill_lock_read_failed".to_string(),
                message: format!("Failed to read Skills CLI lock: {err}"),
            });
            CliLockOwnership::default()
        }
    }
}

fn build_unreadable_item(
    spec: &AgentScanSpec,
    source_kind: AuditSourceKind,
    root_path: &Path,
    entry_path: &Path,
    slug: &str,
    detail: String,
) -> AuditSkillItem {
    let mount_key = canonical_mount_key(entry_path);
    AuditSkillItem {
        display_key: format!("{}::{mount_key}", spec.agent_id),
        mount_key,
        physical_key: None,
        agent_id: spec.agent_id.clone(),
        agent_label: spec.display_name.clone(),
        affected_agents: vec![spec.agent_id.clone()],
        source_kind,
        is_project: spec.is_project,
        project_name: spec.project_name.clone(),
        slug: slug.to_string(),
        name: slug.to_string(),
        normalized_name: normalize_identity(slug),
        path: entry_path.to_string_lossy().into_owned(),
        root_path: root_path.to_string_lossy().into_owned(),
        link_type: AuditLinkType::UnreadableEntry,
        broken_link_kind: Some(BrokenLinkKind::UnreadableEntry),
        symlink_target: None,
        ownership: SkillOwnership::Unknown,
        writable: false,
        write_block_reason: Some("unreadable_entry".to_string()),
        central_skill_id: None,
        central_backed: false,
        central_content_matches: None,
        is_platform_leftover: false,
        has_pending_recovery: false,
        repairable_central_uid: None,
        repairable_central_preview: None,
        visibility: SkillVisibility::Automatic,
        visibility_source: "unreadable".to_string(),
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes: 0,
        file_count: 0,
        disk_truncated: false,
        top_files: Vec::new(),
        raw_catalog_tokens: None,
        effective_catalog_tokens: 0,
        estimated_catalog_bytes: 0,
        description_chars: 0,
        description_text: String::new(),
        body_tokens: None,
        body_lines: 0,
        skill_md_sha256: None,
        usage_coverage: UsageCoverage::Unavailable,
        call_count: None,
        last_used_ms: None,
        unused_days_elapsed: None,
        issues: vec![AuditIssueKind::BrokenOrLeftover],
        issue_details: vec![detail],
        observation_row_id: None,
    }
}

fn inspect_skill_entry(
    entry_path: &Path,
    slug: &str,
    meta: &std::fs::Metadata,
    ctx: &ScanCtx<'_>,
    central_index: &mut CentralIndex,
    warnings: &mut Vec<AuditWarning>,
) -> AuditSkillItem {
    let spec = ctx.spec;
    let source_kind = ctx.source_kind;
    let root_path = ctx.root_path;
    let root_is_alias = ctx.root_is_alias;
    let mount_key = canonical_mount_key(entry_path);
    let display_key = format!("{}::{mount_key}", spec.agent_id);
    let is_link = is_reparse_or_symlink(meta);
    let obs_row_id = ctx
        .db_ctx
        .observation_row_ids
        .get(&(spec.agent_id.clone(), mount_key.clone()))
        .cloned();

    let mut symlink_target: Option<String> = None;
    let mut broken_kind: Option<BrokenLinkKind> = None;

    if is_link {
        match inspect_link_kind_and_target(entry_path) {
            Ok((_, resolved_target)) => {
                symlink_target = Some(resolved_target.to_string_lossy().into_owned());
                if !resolved_target.exists() {
                    broken_kind = Some(BrokenLinkKind::DanglingTarget);
                } else if !resolved_target.is_dir()
                    || !is_regular_skill_md(&resolved_target.join("SKILL.md"))
                {
                    broken_kind = Some(BrokenLinkKind::TargetMissingSkillMd);
                }
            }
            Err(err) => {
                warnings.push(AuditWarning {
                    source: entry_path.to_string_lossy().into_owned(),
                    code: "link_inspect_failed".to_string(),
                    message: format!("Failed to inspect directory link: {err}"),
                });
                return build_unreadable_item(
                    spec,
                    source_kind,
                    root_path,
                    entry_path,
                    slug,
                    format!("Unreadable link target: {err}"),
                );
            }
        }
    }

    if let Some(bkind) = broken_kind {
        return build_broken_link_item(
            display_key,
            mount_key,
            entry_path,
            slug,
            bkind,
            symlink_target,
            obs_row_id,
            ctx,
            central_index,
        );
    }

    let resolved_dir =
        std::fs::canonicalize(entry_path).unwrap_or_else(|_| entry_path.to_path_buf());
    let physical_key = normalize_path_key(&resolved_dir);
    let link_type = if is_link {
        AuditLinkType::Symlink
    } else if root_is_alias {
        AuditLinkType::Alias
    } else {
        AuditLinkType::Copy
    };

    let disk = measure_directory_disk(&resolved_dir);
    let parsed_doc = inspect_skill_md(
        &resolved_dir,
        entry_path,
        slug,
        &spec.agent_id,
        &physical_key,
        ctx.host_overrides,
        warnings,
    );

    let mut issues = parsed_doc.issues;
    let mut issue_details = parsed_doc.issue_details;

    if disk.total_bytes > HEAVY_DISK_BYTES {
        issues.push(AuditIssueKind::HeavyDisk);
        issue_details.push(format!(
            "Skill directory occupies {:.2} MiB (> 1.00 MiB)",
            disk.total_bytes as f64 / (1024.0 * 1024.0)
        ));
    }

    let is_cli_locked = is_entry_cli_locked(ctx, entry_path);

    let inside_central = central_index.is_inside_central(&physical_key);
    let mut central_skill_id = central_index
        .uid_by_physical(&physical_key)
        .map(str::to_string);
    let mut central_backed = inside_central;
    let mut central_content_matches: Option<bool> = inside_central.then_some(true);

    if !inside_central && link_type == AuditLinkType::Copy {
        let matched = central_index
            .unique_match(slug)
            .or_else(|| central_index.unique_match(&parsed_doc.name))
            .cloned();
        if let Some(central_entry) = matched {
            central_skill_id = Some(central_entry.uid.clone());
            let central_hash = central_index.content_hash(&central_entry.dir);
            let local_hash = compute_directory_content_sha256(&resolved_dir).ok();
            let same = central_hash.is_some() && central_hash == local_hash;
            central_content_matches = Some(same);
            if same {
                central_backed = true;
            }
        }
    }

    let is_platform_leftover = !spec.is_project
        && source_kind == AuditSourceKind::User
        && link_type == AuditLinkType::Copy
        && !central_backed
        && ctx
            .db_ctx
            .is_known_leftover(&spec.agent_id, slug, &mount_key);
    if is_platform_leftover && !issues.contains(&AuditIssueKind::BrokenOrLeftover) {
        issues.push(AuditIssueKind::BrokenOrLeftover);
        issue_details.push("Platform leftover: Central skill no longer exists".to_string());
    }

    let has_pending = ctx
        .db_ctx
        .has_pending_recovery(slug, central_skill_id.as_deref());
    let (ownership, writable, write_block_reason) = resolve_ownership_and_writability(
        spec.is_project,
        source_kind,
        root_is_alias,
        is_cli_locked,
        central_backed,
        has_pending,
    );

    AuditSkillItem {
        display_key,
        mount_key,
        physical_key: Some(physical_key),
        agent_id: spec.agent_id.clone(),
        agent_label: spec.display_name.clone(),
        affected_agents: vec![spec.agent_id.clone()],
        source_kind,
        is_project: spec.is_project,
        project_name: spec.project_name.clone(),
        slug: slug.to_string(),
        name: parsed_doc.name.clone(),
        normalized_name: normalize_identity(&parsed_doc.name),
        path: entry_path.to_string_lossy().into_owned(),
        root_path: root_path.to_string_lossy().into_owned(),
        link_type,
        broken_link_kind: None,
        symlink_target,
        ownership,
        writable,
        write_block_reason,
        central_skill_id,
        central_backed,
        central_content_matches,
        is_platform_leftover,
        has_pending_recovery: has_pending,
        repairable_central_uid: None,
        repairable_central_preview: None,
        visibility: parsed_doc.visibility,
        visibility_source: parsed_doc.visibility_source,
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes: disk.total_bytes,
        file_count: disk.file_count,
        disk_truncated: disk.truncated,
        top_files: disk.top_files,
        raw_catalog_tokens: parsed_doc.raw_catalog_tokens,
        effective_catalog_tokens: parsed_doc.effective_catalog_tokens,
        estimated_catalog_bytes: parsed_doc.estimated_catalog_bytes,
        description_chars: parsed_doc.description_chars,
        description_text: parsed_doc.description_text,
        body_tokens: parsed_doc.body_tokens,
        body_lines: parsed_doc.body_lines,
        skill_md_sha256: parsed_doc.skill_md_sha256,
        usage_coverage: UsageCoverage::Unavailable,
        call_count: None,
        last_used_ms: None,
        unused_days_elapsed: None,
        issues,
        issue_details,
        observation_row_id: obs_row_id,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_broken_link_item(
    display_key: String,
    mount_key: String,
    entry_path: &Path,
    slug: &str,
    bkind: BrokenLinkKind,
    symlink_target: Option<String>,
    obs_row_id: Option<String>,
    ctx: &ScanCtx<'_>,
    central_index: &CentralIndex,
) -> AuditSkillItem {
    let spec = ctx.spec;
    let source_kind = ctx.source_kind;
    let root_path = ctx.root_path;
    let root_is_alias = ctx.root_is_alias;
    let matched_central = symlink_target
        .as_deref()
        .and_then(|t| Path::new(t).file_name())
        .and_then(|n| central_index.unique_match(&n.to_string_lossy()))
        .or_else(|| central_index.unique_match(slug));
    let repairable_uid = matched_central.map(|c| c.uid.clone());
    let repairable_preview = matched_central.map(|central_entry| {
        let mut scratch_warnings = Vec::new();
        let doc = inspect_skill_md(
            &central_entry.dir,
            entry_path,
            slug,
            &spec.agent_id,
            &central_entry.physical_key,
            ctx.host_overrides,
            &mut scratch_warnings,
        );
        RepairableCentralPreview {
            normalized_name: normalize_identity(&doc.name),
            name: doc.name,
            description_text: doc.description_text,
            visibility: doc.visibility,
            raw_catalog_tokens: doc.raw_catalog_tokens,
            effective_catalog_tokens: doc.effective_catalog_tokens,
            estimated_catalog_bytes: doc.estimated_catalog_bytes,
            body_tokens: doc.body_tokens,
            physical_key: central_entry.physical_key.clone(),
        }
    });
    let is_cli_locked = is_entry_cli_locked(ctx, entry_path);
    let has_pending = ctx
        .db_ctx
        .has_pending_recovery(slug, repairable_uid.as_deref());
    let (ownership, writable, block_reason) = resolve_ownership_and_writability(
        spec.is_project,
        source_kind,
        root_is_alias,
        is_cli_locked,
        false,
        has_pending,
    );
    let detail = match (&repairable_uid, bkind) {
        (Some(uid), _) => format!("Broken link repairable via Central `{uid}`"),
        (None, BrokenLinkKind::DanglingTarget) => "Broken link target does not exist".to_string(),
        (None, BrokenLinkKind::TargetMissingSkillMd) => {
            "Link target exists but lacks a regular SKILL.md".to_string()
        }
        (None, BrokenLinkKind::UnreadableEntry) => "Unreadable entry".to_string(),
    };
    AuditSkillItem {
        display_key,
        mount_key,
        physical_key: None,
        agent_id: spec.agent_id.clone(),
        agent_label: spec.display_name.clone(),
        affected_agents: vec![spec.agent_id.clone()],
        source_kind,
        is_project: spec.is_project,
        project_name: spec.project_name.clone(),
        slug: slug.to_string(),
        name: slug.to_string(),
        normalized_name: normalize_identity(slug),
        path: entry_path.to_string_lossy().into_owned(),
        root_path: root_path.to_string_lossy().into_owned(),
        link_type: AuditLinkType::BrokenLink,
        broken_link_kind: Some(bkind),
        symlink_target,
        ownership,
        writable,
        write_block_reason: block_reason,
        central_skill_id: None,
        central_backed: false,
        central_content_matches: None,
        is_platform_leftover: false,
        has_pending_recovery: has_pending,
        repairable_central_uid: repairable_uid,
        repairable_central_preview: repairable_preview,
        visibility: SkillVisibility::Automatic,
        visibility_source: "broken".to_string(),
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes: 0,
        file_count: 0,
        disk_truncated: false,
        top_files: Vec::new(),
        raw_catalog_tokens: None,
        effective_catalog_tokens: 0,
        estimated_catalog_bytes: 0,
        description_chars: 0,
        description_text: String::new(),
        body_tokens: None,
        body_lines: 0,
        skill_md_sha256: None,
        usage_coverage: UsageCoverage::Unavailable,
        call_count: None,
        last_used_ms: None,
        unused_days_elapsed: None,
        issues: vec![AuditIssueKind::BrokenOrLeftover],
        issue_details: vec![detail],
        observation_row_id: obs_row_id,
    }
}

fn resolve_ownership_and_writability(
    is_project: bool,
    source_kind: AuditSourceKind,
    root_is_alias: bool,
    is_cli_locked: bool,
    central_backed: bool,
    has_pending_recovery: bool,
) -> (SkillOwnership, bool, Option<String>) {
    if is_project {
        return (
            SkillOwnership::ManagedLocal,
            false,
            Some("project_readonly".to_string()),
        );
    }
    if source_kind == AuditSourceKind::Plugin {
        return (
            SkillOwnership::ReadOnlyPlugin,
            false,
            Some("read_only_plugin".to_string()),
        );
    }
    if root_is_alias {
        return (
            SkillOwnership::ParentAlias,
            false,
            Some("parent_alias".to_string()),
        );
    }
    if is_cli_locked {
        return (
            SkillOwnership::SkillsCliManaged,
            false,
            Some("skills_cli_managed".to_string()),
        );
    }
    let ownership = if central_backed {
        SkillOwnership::ManagedCentral
    } else {
        SkillOwnership::ManagedLocal
    };
    if has_pending_recovery {
        return (ownership, false, Some("pending_recovery".to_string()));
    }
    (ownership, true, None)
}
