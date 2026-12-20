use super::*;
use crate::i18n::keys::dashboard::{activity, queue, readiness, topTags};
use crate::theme::tokens::Tint;
use crate::ui::{StatTile, StatTileTone, StatTileValue};

#[test]
fn inventory_descriptions_include_zero_large_counts_and_source_shares() {
    let label = SharedString::from("A very long platform name");
    let (_, zero) = Meter::Count.describe(&label, 0, 0);
    assert!(zero.contains(&*label) && zero.ends_with('0'));
    let (value, title) = Meter::Share.describe(&label, 10_000, 15_000);
    assert_eq!(value, "10000");
    assert!(title.contains(&value) && title.contains("67%"));
}

pub(super) enum Meter {
    Count,
    Share,
}

impl Meter {
    fn describe(&self, label: &str, n: usize, max: usize) -> (String, SharedString) {
        use keys::skillsCli::census;
        let value = n.to_string();
        let title = if matches!(self, Self::Share) {
            let share = (100. * n as f64 / max.max(1) as f64).round();
            t_with(
                census::donutTitle,
                &[
                    ("label", label),
                    ("count", &value),
                    ("percent", &share.to_string()),
                ],
            )
        } else {
            t_with(census::barTitle, &[("label", label), ("count", &value)])
        };
        (value, title)
    }
}

/// Identical non-interactive meter scale across a panel, with an explicit
/// text value. The plot itself stays opaque over both window materials.
pub(super) fn meter(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    n: usize,
    max: usize,
    meter: Meter,
    cx: &App,
) -> gpui::Stateful<Div> {
    meter_with_fill(id, label, n, max, meter, theme::tokens(cx).accent, cx)
}

pub(super) fn meter_with_fill(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    n: usize,
    max: usize,
    meter: Meter,
    fill: Tint,
    cx: &App,
) -> gpui::Stateful<Div> {
    let (value, title) = meter.describe(&label, n, max);
    row()
        .id(id)
        .role(Role::Image)
        .aria_label(title.clone())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(ui::with_tooltip(
                    "hint",
                    title,
                    div().overflow_hidden().text_ellipsis().child(label),
                )),
        )
        .child(rail(n, max, fill, cx))
        .child(
            div()
                .min_w(geo::COUNT_MIN_W)
                .text_right()
                .semibold()
                .child(value),
        )
}

fn rail_bar(n: usize, max: usize, fill: Tint, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .w_full()
        .h(geo::RAIL_H)
        .flex_shrink_0()
        .rounded(radius::PILL)
        .overflow_hidden()
        .bg(tokens.pressed.over(tokens.chart_canvas()))
        .child(
            div()
                .h_full()
                .rounded(radius::PILL)
                .w(gpui::relative(n as f32 / max.max(1) as f32))
                .bg(fill),
        )
}

pub(super) fn rail(n: usize, max: usize, fill: Tint, cx: &App) -> Div {
    rail_bar(n, max, fill, cx).flex_1().min_w_0()
}

pub(super) fn track(n: usize, max: usize, cx: &App) -> Div {
    rail(n, max, theme::tokens(cx).accent, cx)
}

fn factor_rail(
    index: usize,
    label: SharedString,
    percent_value: u32,
    percent_text: SharedString,
    cx: &App,
) -> gpui::Stateful<Div> {
    let tokens = theme::tokens(cx);
    let aria = t_with(
        keys::skillsCli::census::barTitle,
        &[("label", &label), ("count", &percent_text)],
    );
    stack()
        .id(("factor", index))
        .role(Role::Image)
        .aria_label(aria)
        .gap(spacing::XS)
        .child(
            row()
                .justify_between()
                .child(
                    muted(label, cx)
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                )
                .child(
                    div()
                        .text_role(TextRole::Meta)
                        .semibold()
                        .text_color(tokens.ink)
                        .child(percent_text),
                ),
        )
        .child(
            rail_bar(percent_value as usize, 100, tokens.accent, cx)
                .debug_selector(move || format!("dashboard-readiness-factor-rail-{index}")),
        )
}

impl DashboardPage {
    pub(super) fn queue(
        &self,
        data: &DashboardModel,
        cache: &DashboardRenderCache,
        cx: &Context<Self>,
    ) -> Div {
        let tile_value = |pick: fn(&cache::CachedSummary) -> SharedString| -> StatTileValue {
            if let Some(summary) = cache.summary.as_ref() {
                StatTileValue::Ready(pick(summary))
            } else if data.summary.failed() {
                StatTileValue::Unavailable
            } else {
                StatTileValue::Loading
            }
        };

        let specs: [(
            &'static str,
            crate::i18n::Key,
            crate::i18n::Key,
            StatTileTone,
            Glyph,
            StatTileValue,
            Action,
        ); 6] = [
            (
                "dashboard-queue-central",
                queue::centralTotal,
                queue::centralTotalDesc,
                StatTileTone::Accent,
                Glyph::Library,
                tile_value(|s| s.central_count.clone()),
                Action::Navigate(Route::Central),
            ),
            (
                "dashboard-updates",
                queue::updates,
                queue::updatesDesc,
                StatTileTone::Secondary,
                Glyph::Download,
                tile_value(|s| s.queue_counts[0].clone()),
                Action::Queue(Queue::Updates),
            ),
            (
                "dashboard-review",
                queue::aiReviews,
                queue::aiReviewsDesc,
                StatTileTone::Secondary,
                Glyph::Sparkles,
                tile_value(|s| s.queue_counts[1].clone()),
                Action::Queue(Queue::Review),
            ),
            (
                "dashboard-uncategorized",
                queue::uncategorized,
                queue::uncategorizedDesc,
                StatTileTone::Neutral,
                Glyph::Tags,
                tile_value(|s| s.queue_counts[2].clone()),
                Action::Queue(Queue::Uncategorized),
            ),
            (
                "dashboard-unassigned",
                queue::unassigned,
                queue::unassignedDesc,
                StatTileTone::Neutral,
                Glyph::CircleQuestionMark,
                tile_value(|s| s.queue_counts[3].clone()),
                Action::Queue(Queue::Unassigned),
            ),
            (
                "dashboard-queue-sources",
                queue::sources,
                queue::sourcesDesc,
                StatTileTone::Neutral,
                Glyph::GitBranch,
                tile_value(|s| s.sources_count.clone()),
                Action::Navigate(Route::Central),
            ),
        ];

        let mut tiles: Vec<AnyElement> = specs
            .into_iter()
            .map(|(id, label_key, desc_key, tone, icon, value, action)| {
                let page = cx.entity();
                let desc = t(desc_key);
                StatTile::new(id, t(label_key), value)
                    .tone(tone)
                    .icon(icon)
                    .hint(desc.clone())
                    .hover_tooltip(desc)
                    .grid_cell()
                    .debug_selector(id)
                    .on_click(move |_, _, cx| {
                        page.update(cx, |_, cx| cx.emit(action.clone()));
                    })
                    .into_any_element()
            })
            .collect();

        let cols = self.queue_cols.max(1);
        let mut grid = stack().gap(spacing::MD);
        while !tiles.is_empty() {
            let take = cols.min(tiles.len());
            grid = grid.child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .min_w_0()
                    .gap(spacing::MD)
                    .children(tiles.drain(..take)),
            );
        }

        let mut body = panel_body().child(grid);
        if data.summary.failed() {
            body = body.child(self.notice(&data.summary, Section::Summary, cx));
        }
        if let Some((done, total)) = self.job {
            let label = t_with(
                k::jobProgress,
                &[
                    ("completed", &done.to_string()),
                    ("total", &total.to_string()),
                ],
            );
            body = body.child(
                panel_well(cx).child(
                    row()
                        .debug_selector(move || format!("dashboard-job-{done}-{total}"))
                        .child(div().semibold().child(t(k::activeJobs)))
                        .child(div().flex_1().child(ui::ProgressBar::new(
                            "dashboard-job",
                            done as f32 / total.max(1) as f32,
                            label.clone(),
                        )))
                        .child(muted(label, cx)),
                ),
            );
        }

        panel_card(cx)
            .debug_selector(|| "dashboard-work-queues".into())
            .child(panel_header(
                t(k::workQueues),
                Some(t(k::workQueuesDesc)),
                None,
                cx,
            ))
            .child(body)
    }

    pub(super) fn health(
        &self,
        data: &DashboardModel,
        cache: &DashboardRenderCache,
        cx: &App,
    ) -> Div {
        use readiness::factors as f;
        let view = data.summary.data();
        let (chip_tone, chip_label) = match view {
            Some(v) => match v.status() {
                Health::Ready => (Tone::Success, readiness::status::ready),
                Health::Review => (Tone::Warning, readiness::status::review),
                Health::Triage => (Tone::Danger, readiness::status::triage),
            },
            None if data.summary.failed() => (Tone::Danger, k::scanState::error),
            None => (Tone::Neutral, k::scanState::loading),
        };
        let status_chip = Some(StatusChip::new(chip_tone, t(chip_label)).into_any_element());

        let panel = panel_card(cx)
            .debug_selector(|| "dashboard-readiness-panel".into())
            .child(panel_header(
                t(readiness::label),
                Some(t(readiness::description)),
                status_chip,
                cx,
            ));

        let factor_keys = [f::categorized, f::described, f::sourced, f::installHealth];
        let (score_tile, factors, failed_notice) =
            if let (Some(view), Some(summary)) = (view, cache.summary.as_ref()) {
                let score = view.score;
                let mut tile = StatTile::new(
                    "dashboard-readiness-tile",
                    t(readiness::scoreLabel),
                    StatTileValue::Ready(summary.score_text.clone()),
                )
                .tone(StatTileTone::Accent)
                .icon(Glyph::Gauge)
                .hint(t(readiness::scoreHint))
                .hover_tooltip(summary.score_aria.clone())
                .debug_selector(format!("dashboard-readiness-{score}"));
                tile = if self.readiness_inline {
                    tile.w(geo::READINESS_SCORE_W)
                } else {
                    tile.grid_cell()
                };
                let rows = stack()
                    .id("dashboard-readiness-factors")
                    .debug_selector(|| "dashboard-readiness-factors".into())
                    .role(Role::Group)
                    .aria_label(t(f::ariaLabel))
                    .flex_1()
                    .min_w_0()
                    .gap(spacing::SM)
                    .children(factor_keys.into_iter().enumerate().map(|(i, key)| {
                        factor_rail(
                            i,
                            t(key),
                            view.factors[i],
                            summary.factor_percents[i].clone(),
                            cx,
                        )
                    }));
                (tile, rows, None)
            } else {
                let value = if data.summary.failed() {
                    StatTileValue::Unavailable
                } else {
                    StatTileValue::Loading
                };
                let mut tile =
                    StatTile::new("dashboard-readiness-tile", t(readiness::scoreLabel), value)
                        .tone(StatTileTone::Accent)
                        .icon(Glyph::Gauge)
                        .hint(t(readiness::scoreHint));
                tile = if self.readiness_inline {
                    tile.w(geo::READINESS_SCORE_W)
                } else {
                    tile.grid_cell()
                };
                let placeholder = SharedString::from(StatTileValue::UNAVAILABLE_TEXT);
                let rows = stack()
                    .id("dashboard-readiness-factors")
                    .debug_selector(|| "dashboard-readiness-factors".into())
                    .role(Role::Group)
                    .aria_label(t(f::ariaLabel))
                    .flex_1()
                    .min_w_0()
                    .gap(spacing::SM)
                    .children(
                        factor_keys
                            .into_iter()
                            .enumerate()
                            .map(|(i, key)| factor_rail(i, t(key), 0, placeholder.clone(), cx)),
                    );
                let notice = data
                    .summary
                    .failed()
                    .then(|| self.notice(&data.summary, Section::Summary, cx));
                (tile, rows, notice)
            };

        let content = if self.readiness_inline {
            div()
                .flex()
                .flex_row()
                .items_center()
                .min_w_0()
                .gap(spacing::LG)
                .child(score_tile)
                .child(factors)
        } else {
            stack().gap(spacing::MD).child(score_tile).child(factors)
        };

        panel.child(panel_body().child(content).children(failed_notice))
    }

    pub(super) fn tags(&self, data: &DashboardModel, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        let panel = panel_card(cx)
            .debug_selector(|| "dashboard-tags-panel".into())
            .child(panel_header(
                t(topTags::title),
                Some(t(topTags::description)),
                None,
                cx,
            ));
        let Some(tags) = data.tags.data() else {
            return panel.child(panel_body().child(self.notice(&data.tags, Section::Tags, cx)));
        };
        if tags.is_empty() {
            return panel
                .child(panel_body().child(panel_well(cx).child(muted(t(topTags::empty), cx))));
        }
        let max = tags.iter().map(|tag| tag.count).max().unwrap_or_default() as usize;
        panel.child(panel_body().children(tags.iter().map(|tag| {
            let id = format!("dashboard-tag-{}", tag.id);
            meter_with_fill(
                SharedString::from(id.clone()),
                tag.name.clone().into(),
                tag.count as usize,
                max,
                Meter::Count,
                tokens.secondary,
                cx,
            )
            .debug_selector(move || id)
        })))
    }

    pub(super) fn activity(
        &self,
        data: &DashboardModel,
        cache: &DashboardRenderCache,
        scrolling: bool,
        cx: &Context<Self>,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let panel = panel_card(cx)
            .debug_selector(|| "dashboard-activity-panel".into())
            .child(panel_header(
                t(activity::title),
                Some(t(activity::description)),
                Some(header_link(
                    "dashboard-activity-logs",
                    t(activity::logs),
                    Action::Navigate(Route::OperationLogs),
                    cx,
                )),
                cx,
            ));
        if data.daily.data().is_none() {
            return panel.child(panel_body().child(self.notice(
                &data.daily,
                Section::Activity,
                cx,
            )));
        }
        let Some(cached) = cache.activity.as_ref() else {
            return panel
                .child(panel_body().child(panel_well(cx).child(muted(t(activity::empty), cx))));
        };
        panel.child(
            panel_body()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .justify_between()
                        .gap(spacing::MD)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_baseline()
                                .gap(spacing::SM)
                                .child(
                                    div()
                                        .debug_selector(|| "dashboard-activity-total".into())
                                        .text_role(TextRole::Display)
                                        .text_color(tokens.ink)
                                        .child(cached.total.clone()),
                                )
                                .child(muted(t(activity::ops), cx)),
                        )
                        .child(
                            muted(cached.date_range.clone(), cx)
                                .debug_selector(|| "dashboard-activity-range".into()),
                        ),
                )
                .child(
                    div()
                        .rounded(radius::WELL)
                        .bg(tokens.chart_canvas())
                        .border_1()
                        .border_color(tokens.border)
                        .p(spacing::SM)
                        .child(
                            div()
                                .debug_selector(|| "dashboard-activity-plot".into())
                                .child(ui::activity_chart(
                                    cached.points.clone(),
                                    cached.accessibility.clone(),
                                    !scrolling,
                                    cx,
                                )),
                        ),
                )
                .child(
                    row()
                        .justify_between()
                        .child(muted(cached.first_date.clone(), cx))
                        .child(muted(cached.last_label.clone(), cx)),
                ),
        )
    }
}
