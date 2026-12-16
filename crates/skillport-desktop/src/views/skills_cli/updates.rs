use super::{HashMap, HashSet, Skill, State};
pub use skillport_core::services::skills_cli::updates::SkillsCliUpdateSkillRow as UpdateRow;
use skillport_core::services::skills_cli::{
    SkillsCliApplySelection as Pin, SkillsCliUpdateStatus as Status,
};

pub fn selectable(skill: &Skill, row: &UpdateRow, reinstall: bool, recovering: bool) -> bool {
    let required = if reinstall {
        Status::BaselineRequired
    } else {
        Status::UpdateAvailable
    };
    !recovering
        && !row.is_stale
        && row.status == required
        && row.skill_name == skill.name
        && !skill
            .placements
            .iter()
            .any(|p| matches!(p.state, State::DirectCopy | State::Conflict))
        && [
            &row.repository_key,
            &row.skill_path,
            &row.pending_revision_sha,
            &row.pending_upstream_digest,
        ]
        .iter()
        .all(|v| v.as_ref().is_some_and(|s| !s.is_empty()))
}

pub fn display_args(row: &UpdateRow) -> String {
    row.argv_preview
        .iter()
        .map(String::as_str)
        .filter(|token| !matches!(*token, "--force" | "--keep-links"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Preserve inventory order across repositories as well as within each call.
pub fn apply_groups(
    skills: &[Skill],
    rows: &[UpdateRow],
    names: &HashSet<String>,
    reinstall: bool,
    recovering: bool,
) -> Vec<(String, Vec<Pin>)> {
    let by_name = rows
        .iter()
        .map(|r| (&r.skill_name, r))
        .collect::<HashMap<_, _>>();
    let mut groups: Vec<(String, Vec<Pin>)> = Vec::new();
    let mut index = HashMap::new();
    for s in skills.iter().filter(|s| names.contains(&s.name)) {
        let Some(row) = by_name.get(&s.name) else {
            continue;
        };
        if !selectable(s, row, reinstall, recovering) {
            continue;
        }
        let (Some(repo), Some(path), Some(rev), Some(digest)) = (
            &row.repository_key,
            &row.skill_path,
            &row.pending_revision_sha,
            &row.pending_upstream_digest,
        ) else {
            continue;
        };
        let group = *index.entry(repo).or_insert_with(|| {
            groups.push((repo.clone(), vec![]));
            groups.len() - 1
        });
        groups[group].1.push(Pin {
            skill_name: s.name.clone(),
            skill_path: path.clone(),
            expected_installed_revision: row.installed_revision_sha.clone(),
            expected_installed_local_digest: row.installed_local_digest.clone(),
            expected_pending_revision: rev.clone(),
            expected_pending_digest: digest.clone(),
        });
    }
    groups
}
