use super::{HashSet, Skill, Target};
use skillport_core::services::settings::policy::validate_setting;

pub const RECENT_KEY: &str = "skills_cli.recent_sources";

pub fn recent_sources(raw: Option<&str>) -> Option<Vec<String>> {
    let raw = raw.unwrap_or("[]");
    validate_setting(RECENT_KEY, raw).ok()?;
    serde_json::from_str(raw).ok()
}

pub fn push_recent(values: &mut Vec<String>, source: &str) {
    let source = source.trim();
    if source.is_empty() {
        return;
    }
    values.retain(|s| s != source);
    values.insert(0, source.to_owned());
    values.truncate(8);
}

#[derive(Clone, Default, Copy, PartialEq, Eq)]
pub enum Step {
    #[default]
    Source,
    Skills,
    Platforms,
}
#[derive(Default)]
pub struct Install {
    pub step: Step,
    pub source: String,
    pub preview: Vec<String>,
    pub names: HashSet<String>,
    pub agents: HashSet<String>,
}
#[derive(Debug, Clone)]
pub struct Selection {
    pub source: String,
    pub skills: Vec<String>,
    pub agents: Vec<String>,
}

impl Install {
    pub fn publish(
        &mut self,
        source: &str,
        mut preview: Vec<String>,
        skills: &[Skill],
        targets: &[Target],
    ) -> bool {
        if self.source.trim() != source {
            return false;
        }
        let installed = skills.iter().map(|s| &s.name).collect::<HashSet<_>>();
        let mut seen = HashSet::new();
        preview.retain(|name| seen.insert(name.clone()));
        self.names = preview
            .iter()
            .filter(|s| !installed.contains(s))
            .cloned()
            .collect();
        self.agents = targets
            .iter()
            .filter(|t| t.default_selected)
            .map(|t| t.id.clone())
            .collect();
        self.preview = preview;
        self.step = Step::Skills;
        true
    }

    pub fn selection(&self, targets: &[Target]) -> Option<Selection> {
        let source = self.source.trim().to_string();
        let skills: Vec<_> = self
            .preview
            .iter()
            .filter(|s| self.names.contains(*s))
            .cloned()
            .collect();
        let agents: Vec<_> = targets
            .iter()
            .filter(|t| self.agents.contains(&t.id))
            .map(|t| t.id.clone())
            .collect();
        if source.is_empty() || skills.is_empty() || agents.is_empty() {
            return None;
        }
        Some(Selection {
            source,
            skills,
            agents,
        })
    }

    pub fn command(&self, spec: &str, targets: &[Target]) -> String {
        let Some(input) = self.selection(targets) else {
            return String::new();
        };
        if spec.trim().is_empty() {
            return String::new();
        }
        let mut tokens = vec!["npx", spec, "add", &input.source];
        for name in &input.skills {
            tokens.extend(["-s", name]);
        }
        tokens.push("-g");
        let mut seen = HashSet::new();
        for target in targets {
            if self.agents.contains(&target.id) && seen.insert(&target.cli_agent) {
                tokens.extend(["-a", &target.cli_agent]);
            }
        }
        tokens.push("-y");
        tokens
            .into_iter()
            .map(|s| {
                if !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-._/:@+".contains(c))
                {
                    s.to_owned()
                } else {
                    format!("{s:?}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}
