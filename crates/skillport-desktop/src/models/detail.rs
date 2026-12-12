//! Resolve the same observation when a detail view is reopened or retried.

use skillport_core::{
    ipc_error::IpcResult,
    operations::skills,
    services::central_skills::{DirectoryTreeEntry, SkillDetail},
};

use super::core_future::state_error;
use crate::{core_state::CoreState, views::skill_document::SkillDocument};

pub struct Detail {
    pub key: SkillKey,
    pub skill: SkillDetail,
    pub document: SkillDocument,
    pub files: IpcResult<Vec<DirectoryTreeEntry>>,
}

/// All reads pass the same skill / agent / row to the bounded core path
/// operations. A failed tree listing need not hide a readable SKILL.md.
pub async fn load_detail(core: &CoreState, key: &SkillKey) -> IpcResult<Detail> {
    let state = core.get().await.map_err(state_error)?;
    let skill = skills::get_skill_detail(
        &state,
        key.skill_id.clone(),
        key.agent_id.clone(),
        key.row_id.clone(),
    )
    .await?;
    let key = SkillKey {
        row_id: Some(skill.row_id.clone())
            .filter(|id| !id.is_empty())
            .or_else(|| key.row_id.clone()),
        ..key.clone()
    };
    let (content, files) = tokio::join!(
        skills::read_file_by_path(
            &state,
            skill.file_path.clone(),
            Some(key.skill_id.clone()),
            key.agent_id.clone(),
            key.row_id.clone()
        ),
        skills::list_directory_tree(
            &state,
            skill.dir_path.clone(),
            Some(key.skill_id.clone()),
            key.agent_id.clone(),
            key.row_id.clone()
        ),
    );
    Ok(Detail {
        skill,
        document: SkillDocument::parse(content?),
        key,
        files,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SkillKey {
    pub skill_id: String,
    pub agent_id: Option<String>,
    pub row_id: Option<String>,
}

impl SkillKey {
    pub fn central(skill_id: impl Into<String>) -> Self {
        Self {
            skill_id: skill_id.into(),
            agent_id: None,
            row_id: None,
        }
    }

    pub fn platform(
        skill_id: impl Into<String>,
        agent_id: impl Into<String>,
        row_id: impl Into<String>,
    ) -> Self {
        Self {
            skill_id: skill_id.into(),
            agent_id: Some(agent_id.into()),
            row_id: Some(row_id.into()),
        }
    }
}
