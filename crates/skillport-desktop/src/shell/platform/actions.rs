use super::*;
use crate::shell::central::manage::PlatformSource;
use crate::theme::typography::{TextRole, TypographyExt as _};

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

    fn most(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rows) = &self.rows else {
            return;
        };
        let Some(library) = self
            .deps
            .central
            .read(cx)
            .library()
            .filter(|l| l.target == self.catalog.read(cx).target)
        else {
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

    pub(super) fn rail(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        if self.results.selectable == 0 || self.rows.is_none() {
            return None;
        }
        let coding = self.agent.category == "coding";
        let n = self.list.read(cx).selection().len();
        let summary = t_with(
            if coding {
                p::transferSelectionSummary
            } else {
                p::batchSelectionSummary
            },
            &[
                ("selectedCount", &n.to_string()),
                ("selectableCount", &self.results.selectable.to_string()),
            ],
        );
        let busy = self.busy(cx);
        let mut rail = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(spacing::XS)
            .px(spacing::MD)
            .pb(spacing::SM)
            .flex_shrink_0()
            .child(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).muted)
                    .child(summary),
            )
            .child(
                div().debug_selector(|| "platform-select-all".into()).child(
                    Button::new("all-results", t(p::transferSelectCurrent))
                        .ghost()
                        .disabled(busy)
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.list.update(cx, |list, cx| list.select_all(cx))
                        })),
                ),
            );
        if coding {
            rail = rail.child(
                div().debug_selector(|| "platform-most".into()).child(
                    Button::new("most-covered", t(p::transferSelectMostUniversal))
                        .ghost()
                        .disabled(busy)
                        .on_click(cx.listener(|page, _, w, cx| page.most(w, cx))),
                ),
            );
        }
        if n > 0 {
            rail = rail.child(
                Button::new("clear-selection", t(p::transferClear))
                    .ghost()
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.list.update(cx, |l, cx| l.clear_selection(cx))
                    })),
            );
            if coding {
                rail = rail.child(
                    div().debug_selector(|| "platform-transfer".into()).child(
                        Button::new("transfer", t(p::transferInstall))
                            .primary()
                            .disabled(busy)
                            .on_click(
                                cx.listener(|page, _, w, cx| page.manage(None, false, w, cx)),
                            ),
                    ),
                );
            }
            rail = rail.child(
                div().debug_selector(|| "platform-delete".into()).child(
                    Button::new("remove", t(p::batchDelete))
                        .disabled(busy)
                        .on_click(cx.listener(|page, _, w, cx| page.manage(None, true, w, cx))),
                ),
            );
        }
        Some(rail)
    }
}
