use super::*;
use crate::shell::central::manage::PlatformSource;

impl PlatformPage {
    pub(super) fn busy(&self, cx: &App) -> bool {
        self.projecting.is_some()
            || self.catalog.read(cx).busy()
            || self.deps.central.read(cx).mutating()
            || self.deps.target.read(cx).state().switching().is_some()
            || self.deps.platforms.read(cx).is_refreshing()
    }

    pub(super) fn manage(
        &self,
        key: Option<&SharedString>,
        remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy(cx)
            || self.catalog.read(cx).target != self.deps.target.read(cx).state().active().id
        {
            return;
        }
        let Some(rows) = &self.rows else {
            return;
        };
        let keys = key
            .map(|k| vec![k.clone()])
            .unwrap_or_else(|| self.list.read(cx).selected_keys());
        let Some(batch) = rows.batch(
            &self.agent.id,
            &keys.iter().map(|k| k.as_ref()).collect::<Vec<_>>(),
        ) else {
            return;
        };
        PlatformSource {
            remove,
            batch,
            label: self.title(),
            selection: key.is_none().then(|| self.list.clone()),
        }
        .open(
            self.deps.central.clone(),
            self.deps.platforms.clone(),
            self.deps.target.clone(),
            window,
            cx,
        );
    }

    /// Central's installs per platform, which `Most universal` compares.
    fn library<'a>(
        &self,
        cx: &'a App,
    ) -> Option<&'a Arc<crate::models::central::library::Library>> {
        self.deps
            .central
            .read(cx)
            .library()
            .filter(|l| l.target == self.catalog.read(cx).target)
    }

    pub(super) fn selection_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        let empty = self.busy(cx) || self.results.visible.is_empty();
        let list = self.list.clone();
        let page = cx.weak_entity();
        let mut items = vec![MenuItem::new(
            "select-results",
            t(p::transferSelectCurrent),
            move |_, cx| list.update(cx, |list, cx| list.select_all(cx)),
        )
        .disabled(empty)];
        if self.agent.category == "coding" {
            items.push(
                MenuItem::new(
                    "select-universal",
                    t(p::transferSelectMostUniversal),
                    move |window, cx| {
                        page.update(cx, |page, cx| page.most(window, cx)).ok();
                    },
                )
                .disabled(empty || self.library(cx).is_none()),
            );
        }
        items
    }

    fn most(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(rows), Some(library)) = (&self.rows, self.library(cx)) else {
            return;
        };
        let keys: Vec<_> = rows
            .most_covered(&self.results.visible, &library.rows)
            .into_iter()
            .map(SharedString::from)
            .collect();
        if keys.is_empty() {
            ui::Toast::info(t(p::transferNoUniversalCoverage)).push(window, cx);
            return;
        }
        self.list.update(cx, |list, cx| {
            list.select_all(cx);
            list.retain_selection(&keys, cx);
        });
    }
}
