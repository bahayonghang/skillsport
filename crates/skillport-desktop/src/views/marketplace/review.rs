use super::Manifest;
use skillport_core::services::github_import::{
    DuplicateResolution as Decision, GitHubRepoPreview, GitHubSkillImportSelection,
};

#[derive(Clone)]
pub struct PreviewInput {
    pub url: String,
    pub branch: Option<String>,
}

impl PreviewInput {
    pub fn new(url: &str, branch: &str) -> Self {
        Self {
            url: url.trim().into(),
            branch: (!branch.trim().is_empty()).then(|| branch.trim().to_owned()),
        }
    }
}

pub struct Choice {
    pub selected: bool,
    pub resolution: Decision,
    pub name: String,
    pub manifest: Option<Manifest>,
    path: String,
}

pub struct Review {
    pub choices: Vec<Choice>,
}

impl Review {
    pub fn new(preview: &GitHubRepoPreview) -> Self {
        Self {
            choices: preview
                .skills
                .iter()
                .map(|s| Choice {
                    selected: true,
                    resolution: if s.conflict.is_some() {
                        Decision::Skip
                    } else {
                        Decision::Overwrite
                    },
                    name: s.skill_id.clone(),
                    path: s.source_path.clone(),
                    manifest: Manifest::build(s.files.as_deref()),
                })
                .collect(),
        }
    }
    pub fn selected(&self) -> impl Iterator<Item = &Choice> {
        self.choices.iter().filter(|c| c.selected)
    }
    pub fn all(&self) -> bool {
        self.choices.iter().all(|c| c.selected)
    }
    pub fn toggle_all(&mut self) {
        let next = !self.all();
        for choice in &mut self.choices {
            choice.selected = next;
        }
    }
    pub fn can_review(&self) -> bool {
        self.selected().next().is_some()
            && self.selected().all(|c| {
                c.manifest.is_some()
                    && (c.resolution != Decision::Rename || !c.name.trim().is_empty())
            })
    }
    pub fn can_confirm(&self, missing_password: bool) -> bool {
        !missing_password
            && self.can_review()
            && self.selected().any(|c| c.resolution != Decision::Skip)
    }
    pub fn selections(&self) -> Vec<GitHubSkillImportSelection> {
        self.selected()
            .map(|c| GitHubSkillImportSelection {
                source_path: c.path.clone(),
                resolution: c.resolution.clone(),
                renamed_skill_id: (c.resolution == Decision::Rename).then(|| c.name.trim().into()),
            })
            .collect()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    None,
    Preview,
    Token,
    Password,
    DefaultBranch,
    Retry,
}

impl Recovery {
    pub fn from_code(code: &str) -> Self {
        match code {
            "github_import.rate_limited"
            | "github_import.access_denied"
            | "github_import.configured_token_failed" => Self::Token,
            "github_import.branch_not_found" => Self::DefaultBranch,
            "github_import.transport_failed" => Self::Retry,
            "credential.ssh_password_unavailable" => Self::Password,
            s if s.starts_with("github_import.preview") => Self::Preview,
            _ => Self::None,
        }
    }
}

pub fn progress_percent(files: usize, total_files: usize, bytes: u64, total_bytes: u64) -> u8 {
    let (done, total) = if total_bytes > 0 {
        (bytes, total_bytes)
    } else {
        (files as u64, total_files as u64)
    };
    ((done as f64 / total.max(1) as f64) * 100.)
        .round()
        .min(100.) as u8
}
