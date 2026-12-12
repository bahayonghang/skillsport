//! 1.x skillDetailInstalledPlatformsModel.ts. Use the physical installation
//! rows in the inspector, even when navigation folds Universal agents.

use skillport_core::{
    paths::normalize_stored_path,
    services::{agents::AgentWithStatus, central_skills::SkillInstallationDetail},
};

pub struct InstalledPlatform<'a> {
    pub name: String,
    pub installation: &'a SkillInstallationDetail,
    pub removable: bool,
}

fn root_key(path: &str) -> String {
    let normalized = normalize_stored_path(path);
    if normalized.as_bytes().get(1) == Some(&b':')
        || normalized.starts_with("//")
        || path.contains('\\')
    {
        normalized.to_lowercase()
    } else {
        normalized
    }
}

pub fn shared_root(agents: &[AgentWithStatus], agent: &AgentWithStatus) -> bool {
    agents
        .iter()
        .find(|item| item.id == "central")
        .is_some_and(|central| {
            !central.global_skills_dir.is_empty()
                && root_key(&central.global_skills_dir) == root_key(&agent.global_skills_dir)
        })
}

pub fn installed_platforms<'a>(
    agents: &[AgentWithStatus],
    records: &'a [SkillInstallationDetail],
    central: bool,
    read_only: bool,
) -> Vec<InstalledPlatform<'a>> {
    let mut rows = records
        .iter()
        .filter(|record| record.agent_id != "central")
        .map(|installation| {
            let agent = agents
                .iter()
                .find(|agent| agent.id == installation.agent_id);
            InstalledPlatform {
                name: agent
                    .map(|agent| &agent.display_name)
                    .unwrap_or(&installation.agent_id)
                    .clone(),
                installation,
                removable: !(read_only
                    || central && agent.is_some_and(|agent| shared_root(agents, agent))),
            }
        })
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| super::platform_targets::compare_names(&a.name, &b.name));
    rows
}

#[cfg(test)]
mod tests {
    use skillport_core::services::{
        agents::AgentWithStatus, central_skills::SkillInstallationDetail,
    };

    #[test]
    fn installed_platforms_fall_back_to_ids_hide_central_and_protect_shared_roots() {
        let agent = |id: &str, name: &str, dir: &str| AgentWithStatus {
            id: id.into(),
            display_name: name.into(),
            global_skills_dir: dir.into(),
            category: "coding".into(),
            is_enabled: true,
            is_detected: true,
            is_builtin: true,
            project_skills_dir: None,
            icon_name: None,
        };
        let agents = [
            agent("central", "Central", "C:/技巧/Skills/"),
            agent("shared", "alpha", "c:/技巧/skills"),
            agent("other", "Beta", "C:/other"),
        ];
        let records = ["central", "other", "unknown", "shared"].map(|id| SkillInstallationDetail {
            skill_id: "inspect".into(),
            agent_id: id.into(),
            installed_path: format!("/{id}"),
            link_type: "copy".into(),
            installed_at: String::new(),
            symlink_target: None,
        });
        let rows = super::installed_platforms(&agents, &records, true, false);
        assert_eq!(
            rows.iter()
                .map(|row| (row.name.as_str(), row.removable))
                .collect::<Vec<_>>(),
            [("alpha", false), ("Beta", true), ("unknown", true)]
        );
        assert!(super::installed_platforms(&agents, &records, false, true)
            .iter()
            .all(|row| !row.removable));
    }
}
