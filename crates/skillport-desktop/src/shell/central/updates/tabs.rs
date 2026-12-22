//! Compact count-pill bucket tab strip for Update Center inventory review,
//! delegating tab-bar rendering and ARIA keyboard navigation to `ui::CountTabStrip`.

use super::*;
use crate::ui::{CountTabItem, CountTabPillTone, CountTabStrip};

pub(super) fn tab_meta(tab: Tab) -> (&'static str, i18n::Key, i18n::Key) {
    use Tab::*;
    match tab {
        Updates => (
            "update-tab-updates",
            u::tabLabels::updatable,
            u::tabs::updatable,
        ),
        Added => ("update-tab-added", u::tabLabels::added, u::tabs::added),
        Skipped => (
            "update-tab-skipped",
            u::tabLabels::skipped,
            c::repositorySyncSkippedChip,
        ),
        Missing => (
            "update-tab-missing",
            u::tabLabels::missing,
            u::tabs::missing,
        ),
        Failed => ("update-tab-failed", u::tabLabels::failed, u::tabs::failed),
        Duplicates => (
            "update-tab-duplicates",
            u::tabLabels::duplicates,
            u::tabs::duplicates,
        ),
        Leftovers => (
            "update-tab-leftovers",
            u::tabLabels::deletedPlatformCopies,
            u::tabs::deletedPlatformCopies,
        ),
        Orphans => (
            "update-tab-orphans",
            u::tabLabels::orphans,
            u::tabs::orphans,
        ),
        Unsupported => (
            "update-tab-unsupported",
            u::tabLabels::unsupported,
            u::tabs::unsupported,
        ),
    }
}

fn pill_tone(tab: Tab, selected: bool) -> CountTabPillTone {
    if selected {
        CountTabPillTone::Active
    } else if tab == Tab::Failed {
        CountTabPillTone::Danger
    } else {
        CountTabPillTone::Count
    }
}

impl Center {
    pub(super) fn tabs(
        &self,
        review: &Review,
        _window: &mut Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let visible = review.tabs();
        let selected_idx = visible.iter().position(|&t| t == self.tab).unwrap_or(0);
        let items = visible
            .iter()
            .enumerate()
            .map(|(index, &tab)| {
                let (id, label_key, accessible_key) = tab_meta(tab);
                let n = review.count(tab);
                let selected = index == selected_idx;
                let focus = self
                    .tab_focus
                    .get(&tab)
                    .cloned()
                    .expect("every Tab variant has a focus handle");
                CountTabItem {
                    id: id.into(),
                    label: t(label_key),
                    aria_label: count(accessible_key, n),
                    count: n,
                    selected,
                    pill_tone: pill_tone(tab, selected),
                    focus,
                }
            })
            .collect();

        let entity = cx.weak_entity();
        CountTabStrip::new("update-bucket-tabs", t(u::tabLabels::listAria), items).on_select(
            move |idx, move_focus, w, cx| {
                if let Some(&tab) = visible.get(idx) {
                    entity
                        .update(cx, |m, cx| m.select_tab(tab, move_focus, w, cx))
                        .ok();
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unselected_failed_bucket_uses_the_danger_pill() {
        for tab in Tab::ALL {
            assert_eq!(pill_tone(tab, true), CountTabPillTone::Active);
            let resting = if tab == Tab::Failed {
                CountTabPillTone::Danger
            } else {
                CountTabPillTone::Count
            };
            assert_eq!(pill_tone(tab, false), resting);
        }
    }
}
