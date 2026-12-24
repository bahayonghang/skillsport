//! Opening a card: the detail of its skill over the page.
use super::*;
use crate::{models::detail::SkillKey, views::detail};
use skillport_core::services::projects::ProjectSkillOrigin;

impl Page {
    /// A skill of the project opens read-only where it is. Every other card
    /// is keyed by its Central skill, installed here or not.
    pub(super) fn open_skill(
        &mut self,
        key: &SharedString,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.id.clone() else {
            return;
        };
        let shown = self.board.as_ref().and_then(|board| board.installed(key));
        let own = shown.filter(|skill| skill.origin == ProjectSkillOrigin::Project);
        let location = own.map(|skill| skill.locations[0].id.clone());
        self.hold(key, None, true, w, cx);
        let closed = Self::dialog_closed(cx);
        match location {
            Some(location) => {
                let model = &self.deps.model;
                detail::open_project_preview(model, &project, location, closed, w, cx)
            }
            None => detail::open_drawer_then(SkillKey::central(key.as_ref()), closed, w, cx),
        }
    }
}
