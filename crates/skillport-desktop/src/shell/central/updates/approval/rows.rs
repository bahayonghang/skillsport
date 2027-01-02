//! Categorized read-only decision row builders for the Update Center approval
//! workbench (`approval.rs`), ordered from highest risk (deletions / cleanups)
//! to safe updates and additions.

use super::super::*;
use crate::ui::Tone;
use crate::views::central::updates::chips_for_row;
use skillport_core::services::central_updates::inventory::SkillUpdateDecisions;
use u::approval as ap;

pub(super) struct ApprovalRow {
    pub(super) selector: String,
    pub(super) badge_label: SharedString,
    pub(super) badge_tone: Tone,
    pub(super) title: SharedString,
    pub(super) agent: Option<(String, SharedString)>,
    pub(super) detail: SharedString,
    pub(super) detail_mono: bool,
    pub(super) danger_title: bool,
}

impl Center {
    pub(super) fn row_meta_summary(&self, r: &Review, tab: Tab, idx: usize) -> SharedString {
        let repo_lookup = |id: &str| {
            self.library
                .repositories
                .iter()
                .find(|item| item.repository.id == id)
                .map(|item| &item.repository)
        };
        chips_for_row(r, tab, idx, repo_lookup)
            .into_iter()
            .map(|chip| chip.value.to_string())
            .collect::<Vec<_>>()
            .join(" · ")
            .into()
    }

    pub(super) fn build_force_rows(&self, r: &Review, d: &Draft) -> Vec<ApprovalRow> {
        let mut rows = Vec::new();
        for (idx, item) in r.data.updatable.iter().enumerate() {
            if !d.updates.contains(&item.state.skill_id) {
                continue;
            }
            let detail = self.row_meta_summary(r, Tab::Updates, idx);
            rows.push(ApprovalRow {
                selector: format!("apply-review-{}", rows.len()),
                badge_label: t(ap::actionForceOverwrite),
                badge_tone: Tone::Warning,
                title: self.skill_label(&item.state.skill_id),
                agent: None,
                detail,
                detail_mono: false,
                danger_title: false,
            });
        }
        rows
    }

    pub(super) fn build_mirror_rows(
        &self,
        plan: &MirrorPlan,
        cx: &App,
    ) -> (Vec<ApprovalRow>, usize) {
        let mut rows = Vec::new();
        let mut copies = 0usize;
        for item in plan.deletions() {
            rows.push(ApprovalRow {
                selector: format!("mirror-review-{}", rows.len()),
                badge_label: t(u::actions::delete),
                badge_tone: Tone::Danger,
                title: self.skill_label(&item.skill_id),
                agent: None,
                detail: item.central_path.clone().into(),
                detail_mono: true,
                danger_title: true,
            });
            for copy in &item.copy_installations {
                copies += 1;
                rows.push(ApprovalRow {
                    selector: format!("mirror-review-{}", rows.len()),
                    badge_label: t(u::mirrorDeleteCopy),
                    badge_tone: Tone::Danger,
                    title: self.skill_label(&item.skill_id),
                    agent: Some((copy.agent_id.clone(), self.agent_label(&copy.agent_id, cx))),
                    detail: copy.path.clone().into(),
                    detail_mono: true,
                    danger_title: true,
                });
            }
            for agent_id in &item.auto_removed_agent_ids {
                rows.push(ApprovalRow {
                    selector: format!("mirror-review-{}", rows.len()),
                    badge_label: t(u::mirrorUnlink),
                    badge_tone: Tone::Warning,
                    title: self.skill_label(&item.skill_id),
                    agent: Some((agent_id.clone(), self.agent_label(agent_id, cx))),
                    detail: SharedString::default(),
                    detail_mono: false,
                    danger_title: false,
                });
            }
        }
        for id in plan.updates() {
            rows.push(ApprovalRow {
                selector: format!("mirror-review-{}", rows.len()),
                badge_label: t(u::actions::overwrite),
                badge_tone: Tone::Warning,
                title: self.skill_label(id),
                agent: None,
                detail: SharedString::default(),
                detail_mono: false,
                danger_title: false,
            });
        }
        for (repo, path, id) in plan.additions() {
            rows.push(ApprovalRow {
                selector: format!("mirror-review-{}", rows.len()),
                badge_label: t(keys::common::import),
                badge_tone: Tone::Info,
                title: id.to_owned().into(),
                agent: None,
                detail: format!("{repo} · {path}").into(),
                detail_mono: true,
                danger_title: false,
            });
        }
        (rows, copies)
    }

    pub(super) fn build_cleanup_rows(
        &self,
        plan: SkillUpdateDecisions,
        cx: &App,
    ) -> Vec<ApprovalRow> {
        let mut rows = Vec::new();
        for g in plan.remove_platform_duplicates {
            let agent_name = self.agent_label(&g.agent_id, cx);
            let title = self.skill_label(&g.skill_id);
            for path in g.paths {
                rows.push(ApprovalRow {
                    selector: format!("cleanup-review-{}", rows.len()),
                    badge_label: t(ap::actionDuplicate),
                    badge_tone: Tone::Danger,
                    title: title.clone(),
                    agent: Some((g.agent_id.clone(), agent_name.clone())),
                    detail: path.into(),
                    detail_mono: true,
                    danger_title: true,
                });
            }
        }
        for g in plan.remove_deleted_platform_copies {
            let agent_name = self.agent_label(&g.agent_id, cx);
            let title = self.skill_label(&g.skill_id);
            for path in g.paths {
                rows.push(ApprovalRow {
                    selector: format!("cleanup-review-{}", rows.len()),
                    badge_label: t(ap::actionLeftover),
                    badge_tone: Tone::Danger,
                    title: title.clone(),
                    agent: Some((g.agent_id.clone(), agent_name.clone())),
                    detail: path.into(),
                    detail_mono: true,
                    danger_title: true,
                });
            }
        }
        rows
    }

    pub(super) fn build_plan_rows(
        &self,
        r: &Review,
        plan: SkillUpdateDecisions,
        cx: &App,
    ) -> Vec<ApprovalRow> {
        let mut rows = Vec::new();
        for request in plan.delete_missing {
            let agents: Vec<String> = request
                .remove_agent_ids
                .iter()
                .map(|id| self.agent_label(id, cx).to_string())
                .collect();
            let detail = if agents.is_empty() {
                r.previews
                    .get(&request.skill_id)
                    .map(|p| p.central_path.clone())
                    .unwrap_or_default()
            } else {
                agents.join(", ")
            };
            rows.push(ApprovalRow {
                selector: format!("delete-review-{}", request.skill_id),
                badge_label: t(ap::actionDelete),
                badge_tone: Tone::Danger,
                title: self.skill_label(&request.skill_id),
                agent: None,
                detail: detail.into(),
                detail_mono: agents.is_empty(),
                danger_title: true,
            });
        }
        let mut cleanup_idx = 0usize;
        for (badge, groups) in [
            (
                ap::actionDuplicate,
                plan.remove_platform_duplicates
                    .into_iter()
                    .map(|g| (g.agent_id, g.skill_id, g.paths))
                    .collect::<Vec<_>>(),
            ),
            (
                ap::actionLeftover,
                plan.remove_deleted_platform_copies
                    .into_iter()
                    .map(|g| (g.agent_id, g.skill_id, g.paths))
                    .collect::<Vec<_>>(),
            ),
        ] {
            for (agent_id, skill_id, paths) in groups {
                let agent_name = self.agent_label(&agent_id, cx);
                let title = self.skill_label(&skill_id);
                for path in paths {
                    rows.push(ApprovalRow {
                        selector: format!("cleanup-review-{cleanup_idx}"),
                        badge_label: t(badge),
                        badge_tone: Tone::Danger,
                        title: title.clone(),
                        agent: Some((agent_id.clone(), agent_name.clone())),
                        detail: path.into(),
                        detail_mono: true,
                        danger_title: true,
                    });
                    cleanup_idx += 1;
                }
            }
        }
        let mut apply_idx = 0usize;
        for skill_id in plan.keep_missing {
            let detail = r
                .data
                .remote_missing
                .iter()
                .position(|m| m.state.skill_id == skill_id)
                .map(|idx| self.row_meta_summary(r, Tab::Missing, idx))
                .unwrap_or_default();
            rows.push(ApprovalRow {
                selector: format!("apply-review-{apply_idx}"),
                badge_label: t(ap::actionKeep),
                badge_tone: Tone::Warning,
                title: self.skill_label(&skill_id),
                agent: None,
                detail,
                detail_mono: false,
                danger_title: false,
            });
            apply_idx += 1;
        }
        for skill_id in plan.updates {
            let detail = r
                .data
                .updatable
                .iter()
                .position(|u| u.state.skill_id == skill_id)
                .map(|idx| self.row_meta_summary(r, Tab::Updates, idx))
                .unwrap_or_default();
            rows.push(ApprovalRow {
                selector: format!("apply-review-{apply_idx}"),
                badge_label: t(ap::actionUpdate),
                badge_tone: Tone::Success,
                title: self.skill_label(&skill_id),
                agent: None,
                detail,
                detail_mono: false,
                danger_title: false,
            });
            apply_idx += 1;
        }
        for group in plan.import_additions {
            let repo = self.repo_label(Some(&group.repository_id));
            for sel in group.selections {
                let title = sel
                    .renamed_skill_id
                    .as_deref()
                    .map(|id| SharedString::from(id.to_owned()))
                    .or_else(|| {
                        r.data
                            .remote_added
                            .iter()
                            .chain(r.skipped.iter())
                            .find(|item| {
                                item.repository_id == group.repository_id
                                    && item.source_path == sel.source_path
                            })
                            .map(|item| SharedString::from(item.skill_name.clone()))
                    })
                    .unwrap_or_else(|| SharedString::from(sel.source_path.clone()));
                rows.push(ApprovalRow {
                    selector: format!("apply-review-{apply_idx}"),
                    badge_label: t(ap::actionImport),
                    badge_tone: Tone::Info,
                    title,
                    agent: None,
                    detail: format!("{repo} · {}", sel.source_path).into(),
                    detail_mono: true,
                    danger_title: false,
                });
                apply_idx += 1;
            }
        }
        for req in plan.unskip_additions {
            let repo = self.repo_label(Some(&req.repository_id));
            rows.push(ApprovalRow {
                selector: format!("apply-review-{apply_idx}"),
                badge_label: t(ap::actionRestore),
                badge_tone: Tone::Info,
                title: req.source_path.clone().into(),
                agent: None,
                detail: format!("{repo} · {}", req.source_path).into(),
                detail_mono: true,
                danger_title: false,
            });
            apply_idx += 1;
        }
        for req in plan.skip_additions {
            let repo = self.repo_label(Some(&req.repository_id));
            rows.push(ApprovalRow {
                selector: format!("apply-review-{apply_idx}"),
                badge_label: t(ap::actionSkip),
                badge_tone: Tone::Neutral,
                title: req.skill_name.into(),
                agent: None,
                detail: format!("{repo} · {}", req.source_path).into(),
                detail_mono: true,
                danger_title: false,
            });
            apply_idx += 1;
        }
        rows
    }
}
