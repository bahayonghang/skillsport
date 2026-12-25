//! The platforms: a button for each one with calls, and a menu with the state
//! of all of them.

use super::*;
use ui::{Menu, MenuItem};

impl Page {
    pub(super) fn sources(&self, cx: &Context<Self>) -> Div {
        let current = &self.model.read(cx).source;
        let providers = self.snapshot.iter().flat_map(|p| &p.providers);
        let used = providers.enumerate().filter(|(_, p)| p.call_count > 0);
        let all = (0, None, t(k::platformFilter::all));
        let buttons = std::iter::once(all)
            .chain(used.map(|(i, p)| {
                let name = p.display_name.clone();
                (i + 1, Some(name.clone()), name.into())
            }))
            .map(|(index, source, label)| {
                let selected = source == *current;
                let button = Button::new(("usage-platform", index), label).on_click(cx.listener(
                    move |p, _, _, cx| p.model.update(cx, |m, cx| m.select(source.clone(), cx)),
                ));
                div()
                    .debug_selector(move || format!("usage-source-{index}"))
                    .child(if selected {
                        button.primary()
                    } else {
                        button.ghost()
                    })
            });
        row()
            .debug_selector(|| "usage-sources".into())
            .items_start()
            .child(row().flex_1().flex_wrap().children(buttons))
            .child(self.source_states(cx))
    }

    fn source_states(&self, cx: &Context<Self>) -> Div {
        let model = &self.model;
        let current = &model.read(cx).source;
        let providers = self
            .snapshot
            .as_ref()
            .map_or(&[][..], |p| p.providers.as_slice());
        let available = providers.iter().filter(|p| p.available).count();
        let title = t(k::panels::providers);
        let summary = format!(
            "{title} · {}",
            t_with(
                k::providerSummary,
                &[
                    ("available", &available.to_string()),
                    ("total", &providers.len().to_string()),
                ],
            )
        );
        let items = providers.iter().enumerate().map(|(i, p)| {
            let state = t(if p.available {
                k::available
            } else {
                k::unavailable
            });
            let model = model.clone();
            let source = Some(p.display_name.clone());
            MenuItem::new(("provider", i), p.display_name.clone(), {
                let source = source.clone();
                move |_, cx| model.update(cx, |m, cx| m.select(source.clone(), cx))
            })
            .detail(format!(
                "{state} · {} {}",
                view::grouped(p.call_count),
                t(k::callsShort)
            ))
            .checked(source == *current)
            // Without calls there is nothing to switch to.
            .disabled(p.call_count == 0)
        });
        let trigger = Button::new("usage-health-toggle", title)
            .ghost()
            .trailing_icon(IconName::ChevronDown)
            .accessible_name(summary.clone())
            .disabled(self.snapshot.is_none());
        div()
            .debug_selector(|| "usage-health".into())
            .flex_shrink_0()
            .child(Menu::new("usage-health-menu", trigger, items.collect()).label(summary))
    }
}
