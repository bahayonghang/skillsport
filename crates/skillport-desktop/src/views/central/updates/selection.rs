//! What the current decisions are made of.
//!
//! The footer note lists these parts and the primary button shows their sum,
//! so the two always add up.

use gpui::SharedString;
use skillport_core::services::central_updates::inventory::SkillUpdateDecisions;

use crate::i18n::{self, catalog, keys::central::updateCenter::selectionParts as s, Language};

/// One kind of decision; declaration order matches display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectionPart {
    Updates,
    Imports,
    Skips,
    Reshows,
    Keeps,
    Deletions,
    CleanupPaths,
}

fn selection_parts(d: &SkillUpdateDecisions) -> [(SelectionPart, usize); 7] {
    let imports = d.import_additions.iter().map(|g| g.selections.len()).sum();
    let duplicates = d.remove_platform_duplicates.iter().map(|g| g.paths.len());
    let leftovers = d
        .remove_deleted_platform_copies
        .iter()
        .map(|g| g.paths.len());
    [
        (SelectionPart::Updates, d.updates.len()),
        (SelectionPart::Imports, imports),
        (SelectionPart::Skips, d.skip_additions.len()),
        (SelectionPart::Reshows, d.unskip_additions.len()),
        (SelectionPart::Keeps, d.keep_missing.len()),
        (SelectionPart::Deletions, d.delete_missing.len()),
        (
            SelectionPart::CleanupPaths,
            duplicates.chain(leftovers).sum(),
        ),
    ]
}

pub fn decision_count(d: &SkillUpdateDecisions) -> usize {
    selection_parts(d).iter().map(|(_, n)| n).sum()
}

/// The non-zero parts on one line, or a note that nothing is selected.
pub fn selection_summary(d: &SkillUpdateDecisions) -> SharedString {
    selection_summary_in(d, i18n::language())
}

fn selection_summary_in(d: &SkillUpdateDecisions, language: Language) -> SharedString {
    let parts: Vec<_> = selection_parts(d)
        .into_iter()
        .filter(|&(_, n)| n > 0)
        .map(|(part, n)| {
            let key = match part {
                SelectionPart::Updates => s::updates,
                SelectionPart::Imports => s::imports,
                SelectionPart::Skips => s::skips,
                SelectionPart::Reshows => s::reshows,
                SelectionPart::Keeps => s::keeps,
                SelectionPart::Deletions => s::deletions,
                SelectionPart::CleanupPaths => s::cleanupPaths,
            };
            catalog().t_count(language, key, n, &[])
        })
        .collect();
    if parts.is_empty() {
        catalog().t(language, s::none)
    } else {
        parts.join(&catalog().t(language, s::separator)).into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Choice, Draft, Review, Tab};
    use super::*;
    use serde_json::json;
    use SelectionPart::*;

    fn addition(path: &str, conflict: Option<&str>) -> serde_json::Value {
        json!({
            "repositoryId": "repo", "sourcePath": path, "skillId": path, "skillName": path,
            "conflictExistingSkillId": conflict
        })
    }

    fn state(id: &str, status: &str) -> serde_json::Value {
        json!({"state": {"skill_id": id, "source_type": "github", "status": status}})
    }

    /// Every kind of decision at least once, with repeated cleanup paths and a
    /// conflict that is also missing from the remote.
    fn mixed() -> (Review, Draft) {
        let mut review = Review::new(
            serde_json::from_value(json!({
                "updatable": [
                    state("u1", "update_available"),
                    state("u2", "update_available"),
                    state("u3", "update_available")
                ],
                "remoteAdded": [
                    addition("import", None),
                    addition("rename", Some("taken")),
                    addition("skip", Some("taken")),
                    addition("delete-conflict", Some("old")),
                    addition("delete-missing-conflict", Some("gone")),
                    addition("pending", None)
                ],
                "remoteMissing": [
                    state("gone", "remote_missing"),
                    state("kept", "remote_missing")
                ],
                "platformDuplicates": [
                    {"agentId": "alpha", "skillId": "d", "skillName": "D",
                     "writablePaths": ["d1", "d1", "plugin"], "pluginPaths": ["plugin"]}
                ],
                "deletedPlatformCopies": [
                    {"agentId": "alpha", "skillId": "l", "skillName": "L",
                     "writablePaths": ["l1", "l2", "l2"]}
                ],
                "orphans": [], "failedRepositories": [], "generatedAt": ""
            }))
            .unwrap(),
        );
        for path in ["still-skipped", "reshow", "import-after-all"] {
            review
                .skipped
                .push(serde_json::from_value(addition(path, None)).unwrap());
        }
        for id in ["old", "gone"] {
            review.previews.insert(
                id.into(),
                serde_json::from_value(json!({
                    "skill_id": id, "skill_name": id, "central_path": "temporary",
                    "copy_installations": [], "auto_removed_agent_ids": []
                }))
                .unwrap(),
            );
        }
        let mut draft = Draft::new(&review, None, true);
        draft.updates.remove("u3");
        draft.added[1] = Choice::Rename("renamed".into());
        draft.added[3] = Choice::DeleteConflict;
        draft.added[4] = Choice::DeleteConflict;
        draft.added[5] = Choice::Pending;
        draft.skipped[1] = Choice::Reshow;
        draft.skipped[2] = Choice::Import;
        draft.delete.insert("gone".into());
        draft.select_cleanup(&review, Tab::Duplicates, true);
        draft.select_cleanup(&review, Tab::Leftovers, true);
        (review, draft)
    }

    #[test]
    fn a_mixed_selection_lists_all_seven_parts_and_they_add_up() {
        let (review, draft) = mixed();
        let plan = draft.decisions(&review, false).unwrap();
        assert_eq!(
            selection_parts(&plan),
            [
                (Updates, 2),
                (Imports, 3),
                (Skips, 2),
                (Reshows, 1),
                (Keeps, 1),
                (Deletions, 2),
                (CleanupPaths, 3),
            ]
        );
        assert_eq!(decision_count(&plan), 14);
        assert_eq!(
            selection_summary_in(&plan, Language::En),
            "2 updates, 3 additions, 2 skipped additions, 1 addition shown again, \
             1 kept skill, 2 deletions, 3 cleanup paths"
        );
        assert_eq!(
            selection_summary_in(&plan, Language::Zh),
            "2 项更新，3 项新增，2 项跳过，1 项重新显示，1 项保留，2 项删除，3 条清理路径"
        );
    }

    #[test]
    fn zero_parts_are_left_out_and_an_empty_selection_says_so() {
        let (mut review, mut draft) = mixed();
        draft.updates.clear();
        draft.added = vec![Choice::Pending; 6];
        draft.skipped = vec![Choice::Pending; 3];
        draft.select_cleanup(&review, Tab::Duplicates, false);
        draft.select_cleanup(&review, Tab::Leftovers, false);
        let plan = draft.decisions(&review, false).unwrap();
        assert_eq!(decision_count(&plan), 2);
        assert_eq!(
            selection_summary_in(&plan, Language::En),
            "1 kept skill, 1 deletion"
        );

        review.data.remote_missing.clear();
        let plan = draft.decisions(&review, false).unwrap();
        assert_eq!(decision_count(&plan), 0);
        assert_eq!(
            selection_summary_in(&plan, Language::En),
            "Nothing selected"
        );
        assert_eq!(selection_summary_in(&plan, Language::Zh), "未选择任何项");

        // "Clean all" plans only hold leftover paths.
        let cleanup = draft.decisions(&review, true).unwrap();
        assert_eq!(decision_count(&cleanup), 2);
        assert_eq!(
            selection_summary_in(&cleanup, Language::En),
            "2 cleanup paths"
        );
    }
}
