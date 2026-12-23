//! Follow the reader's original observation, independently of any write dialogs.
use super::{DetailServices, Origin, SkillDetailView, DRAWER};
use crate::models::{
    central::{management::Finished, updates::Updated},
    platforms::catalog::Refreshed,
    target::TargetSwitched,
};
use crate::ui::close_dialog;
use gpui::{App, Context, Subscription, Window};

pub(super) fn watch(
    origin: Origin<'_>,
    window: &mut Window,
    cx: &mut Context<SkillDetailView>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    if let Origin::Platform(catalog) = origin {
        // Refreshed is emitted only after a successful catalog read. A failed
        // read can clear the list but cannot establish that the record is gone.
        subscriptions.push(cx.subscribe_in(
            catalog,
            window,
            |view, catalog, _: &Refreshed, window, cx| {
                let key = view.model.read(cx).key();
                let same_record = catalog.read(cx).rows.as_ref().is_some_and(|rows| {
                    rows.items.iter().any(|row| {
                        key.row_id.as_ref() == Some(&row.skill.row_id)
                            && key.skill_id == row.skill.id
                    })
                });
                if same_record {
                    view.model.update(cx, |m, cx| m.reload(cx));
                } else {
                    dismiss(window, cx);
                }
            },
        ));
    }
    let Some(services) = cx.try_global::<DetailServices>() else {
        return subscriptions;
    };
    let platforms = services.platforms.clone();
    let central = services.central.clone();
    let target = services.target.clone();
    subscriptions.push(cx.observe(&platforms, |_, _, cx| cx.notify()));
    subscriptions.push(cx.observe(&central, |_, _, cx| cx.notify()));
    // Switching affects install readiness, but only a committed change ends the observation.
    subscriptions.push(cx.observe(&target, |_, _, cx| cx.notify()));
    subscriptions.push(cx.subscribe_in(
        &target,
        window,
        |view, target, _: &TargetSwitched, window, cx| {
            if target.read(cx).state().active().id != view.model.read(cx).observed_target() {
                dismiss(window, cx);
            }
        },
    ));
    subscriptions.push(
        cx.subscribe(&central, move |view, _, event: &Finished, cx| {
            let observed = view.model.read(cx).observed_target();
            if event.target == observed
                && target.read(cx).state().active().id == observed
                && event
                    .result
                    .as_ref()
                    .is_ok_and(|report| report.succeeded > 0)
            {
                view.model.update(cx, |m, cx| m.reload(cx));
            }
        }),
    );
    subscriptions.push(cx.subscribe(&central, |view, _, event: &Updated, cx| {
        if event
            .result
            .as_ref()
            .is_ok_and(|outcome| outcome.report.as_ref().is_some_and(|r| r.succeeded > 0))
        {
            view.model.update(cx, |m, cx| m.reload(cx));
        }
    }));
    subscriptions
}

fn dismiss(window: &mut Window, cx: &mut App) {
    for key in ["remove-install", "overwrite-agent-note", DRAWER] {
        close_dialog(key, window, cx);
    }
}
