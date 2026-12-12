//! Resolve the same observation when a detail view is reopened or retried.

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
