//! Builds the palette's search documents from the shell models (1.x
//! `GlobalSearchDialog` item building): Central skills, platform targets
//! (Universal folded, as in the sidebar), projects, the fixed pages and the
//! palette actions.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::SharedString;
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::services::projects::ProjectDto;

use super::PaletteAction;
use crate::i18n::{keys, t};
use crate::models::central::CentralSkillSummary;
use crate::shell::nav_entries::route_title;
use crate::shell::route::{NavGroup, Route};
use crate::shell::search::{SearchDoc, SearchGroup};
use crate::views::platform_targets::{sidebar_targets, CategoryVisibility};

/// Skills: key = skill id, label = name, description = description.
pub fn skill_docs(skills: &[CentralSkillSummary]) -> Arc<[SearchDoc]> {
    skills
        .iter()
        .map(|skill| {
            SearchDoc::new(
                SearchGroup::Skills,
                skill.id.clone(),
                skill.name.clone(),
                skill.description.clone(),
                &[],
            )
        })
        .collect()
}

/// The skills segment, rebuilt only when Central loads a new list (the same
/// `Arc` means the same list). Shared by the shell and every palette it opens.
#[derive(Clone, Default)]
pub struct SkillIndex(Rc<RefCell<Option<SkillSegment>>>);

type SkillSegment = (Arc<[CentralSkillSummary]>, Arc<[SearchDoc]>);

impl SkillIndex {
    pub(crate) fn clear(&self) {
        self.0.borrow_mut().take();
    }

    /// The cached segment for `skills`, if it was built.
    pub fn cached(&self, skills: &Arc<[CentralSkillSummary]>) -> Option<Arc<[SearchDoc]>> {
        self.0
            .borrow()
            .as_ref()
            .filter(|(source, _)| Arc::ptr_eq(source, skills))
            .map(|(_, docs)| docs.clone())
    }

    pub fn store(&self, skills: Arc<[CentralSkillSummary]>, docs: Arc<[SearchDoc]>) {
        *self.0.borrow_mut() = Some((skills, docs));
    }

    /// The segment for `skills`, built now when not cached.
    pub fn docs(&self, skills: &Arc<[CentralSkillSummary]>) -> Arc<[SearchDoc]> {
        if let Some(docs) = self.cached(skills) {
            return docs;
        }
        let docs = skill_docs(skills);
        self.store(skills.clone(), docs.clone());
        docs
    }
}

/// Platform targets as the sidebar lists them (empty ones included).
pub fn platform_docs(
    agents: &[AgentWithStatus],
    visibility: CategoryVisibility,
    counts: &HashMap<String, usize>,
) -> Vec<SearchDoc> {
    sidebar_targets(agents, visibility, counts, false)
        .into_iter()
        .map(|target| {
            let agent = agents.iter().find(|agent| agent.id == target.id);
            let (label, description) = match (&target.name, agent) {
                (Some(name), Some(agent)) => (
                    SharedString::from(name.clone()),
                    Some(SharedString::from(agent.global_skills_dir.clone())),
                ),
                (Some(name), None) => (SharedString::from(name.clone()), None),
                (None, _) => (
                    t(keys::platformTargets::universalShortLabel),
                    Some(t(keys::platformTargets::universalScope)),
                ),
            };
            let members: Vec<&str> = target.members.iter().map(String::as_str).collect();
            SearchDoc::new(
                SearchGroup::Platforms,
                target.id.clone(),
                label,
                description,
                &members,
            )
        })
        .collect()
}

/// Projects: key = project id, label = name, description = path.
pub fn project_docs(projects: &[ProjectDto]) -> Vec<SearchDoc> {
    projects
        .iter()
        .map(|project| {
            SearchDoc::new(
                SearchGroup::Projects,
                project.id.clone(),
                project.name.clone(),
                Some(project.path.clone()),
                &[],
            )
        })
        .collect()
}

/// The fixed pages ("Go to"): every sidebar entry, the projects list and
/// Settings. Returns the documents and the route behind each key (the slug).
pub fn page_docs() -> (Vec<SearchDoc>, HashMap<SharedString, Route>) {
    let routes = NavGroup::ALL
        .iter()
        .flat_map(|group| group.routes().iter().cloned())
        .chain([Route::Projects, Route::Settings]);
    let mut docs = Vec::new();
    let mut map = HashMap::new();
    for route in routes {
        let key = SharedString::from(route.slug());
        docs.push(SearchDoc::new(
            SearchGroup::Pages,
            key.clone(),
            route_title(&route),
            None::<SharedString>,
            &[route.slug()],
        ));
        map.insert(key, route);
    }
    (docs, map)
}

/// Palette actions: key = action id; keywords match too.
pub fn action_docs(actions: &[PaletteAction]) -> Vec<SearchDoc> {
    actions
        .iter()
        .map(|action| {
            let keywords: Vec<&str> = action.keywords.iter().map(|k| k.as_ref()).collect();
            SearchDoc::new(
                SearchGroup::Actions,
                action.id.clone(),
                action.label.clone(),
                None::<SharedString>,
                &keywords,
            )
        })
        .collect()
}
