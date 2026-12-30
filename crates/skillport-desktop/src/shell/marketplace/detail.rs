use super::*;
use crate::views::marketplace::{Entry, Origin};
use gpui::StatefulInteractiveElement as _;
use keys::detail as d;

pub(super) const KEY: &str = "marketplace-detail";
struct Detail {
    shared: Shared,
    entry: Entry,
    reader: ui::DocumentReader,
    raw: bool,
    rows: ui::FixedRows,
}

pub(super) fn open(shared: Shared, entry: Entry, w: &mut Window, cx: &mut App) {
    let model = shared.model.clone();
    let title = entry.name.clone();
    model.update(cx, |m, cx| m.detail(entry.clone(), cx));
    let view = cx.new(|cx| {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        cx.observe(&shared.central, |_, _, cx| cx.notify()).detach();
        Detail {
            shared,
            entry,
            reader: Default::default(),
            raw: false,
            rows: ui::FixedRows::new(size::LIST_ROW),
        }
    });
    ui::Dialog::new(KEY, title)
        .fixed_height()
        .dismiss_on_backdrop()
        .width(size::DETAIL_DIALOG_W)
        .max_height(size::DETAIL_DIALOG_H)
        .body(view)
        .on_close(move |_, cx| model.update(cx, |m, cx| m.close_detail(cx)))
        .open(w, cx);
}
pub(super) fn install(s: &Shared, entry: Entry, w: &mut Window, cx: &mut App) {
    if entry.installed || s.target.read(cx).state().switching().is_some() {
        return;
    }
    if matches!(entry.origin, Origin::Community { .. } | Origin::Registry(_)) {
        s.model.update(cx, |m, cx| m.install(entry, cx));
        return;
    }
    ui::close_dialog(KEY, w, cx);
    let input = PreviewInput::new(&format!("https://github.com/{}", entry.repo), "");
    s.intents.update(cx, |m, cx| {
        m.open_launcher(cx);
        m.edit(&input.url, "", cx);
        m.set_busy(true, cx);
    });
    s.model
        .update(cx, |m, cx| m.preview(input, Some(entry), cx));
}

impl Render for Detail {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let hairline = tokens.surface_hairline(tokens.dialog_ground());
        let data = self.shared.model.read(cx).detail.body.clone();
        let mut aside = column()
            .w_full()
            .h_full()
            .child(note(t(k::previewPublisher), cx))
            .child(self.entry.publisher.clone())
            .child(note(t(d::repository), cx))
            .child(div().truncate().child(self.entry.repo.clone()))
            .child(self.entry.description.clone());
        let mut body = column().flex_1().h_full();
        let mut tabs = row();
        for (id, key, raw) in [
            ("market-preview", d::preview, false),
            ("market-raw", d::rawSource, true),
        ] {
            let b = Button::new(id, t(key)).on_click(cx.listener(move |p, _, _, cx| {
                p.raw = raw;
                cx.notify();
            }));
            tabs = tabs.child(tagged(
                id,
                if self.raw == raw {
                    b.primary()
                } else {
                    b.ghost()
                },
            ));
        }
        body = body.child(tabs);
        match data {
            None => body = body.child(note(t(k::githubImportMarkdownLoading), cx)),
            Some(Err(e)) => {
                body = body.child(format_backend_error(&e)).child(row().child(
                    Button::new("read-again", t(keys::common::retry)).on_click(cx.listener(
                        |p, _, _, cx| {
                            p.shared
                                .model
                                .update(cx, |m, cx| m.detail(p.entry.clone(), cx));
                        },
                    )),
                ));
            }
            Some(Ok(doc)) => {
                body = body.child(self.shared.explain(self.entry.key(), cx));
                if !doc.yaml.is_empty() {
                    aside = aside.child(note(t(d::frontmatter), cx)).child(
                        div()
                            .id("fields")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .child(doc.yaml.clone()),
                    );
                }
                body = body.child(
                    div()
                        .debug_selector(|| "market-reader-card".into())
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .w_full()
                        .bg(tokens.modal_card_surface())
                        .border_1()
                        .border_color(hairline)
                        .rounded(theme::tokens::radius::CARD)
                        .p(spacing::XL)
                        .overflow_hidden()
                        .child(
                            if self.raw {
                                tagged("market-source", self.reader.source(&doc.raw, w, cx))
                            } else {
                                tagged("market-markdown", self.reader.preview(&doc.markdown, cx))
                            }
                            .flex_1()
                            .min_h_0(),
                        ),
                );
            }
        }
        let model = self.shared.model.read(cx);
        let key = self.entry.key();
        if let Origin::Community { installs, stars } = self.entry.origin {
            aside = aside.child(note(
                t_with(k::skillsShInstalls, &[("count", &installs.to_string())]),
                cx,
            ));
            if let Some(stars) = stars {
                aside = aside.child(note(
                    t_with(k::skillsShStars, &[("count", &stars.to_string())]),
                    cx,
                ));
            }
            aside = aside.child(t(d::fileTreeTitle)).child(
                div().flex_1().min_h(size::LIST_ROW * 2.).child(
                    ui::virtual_list(
                        cx.entity(),
                        "market-files",
                        self.rows.sizes(model.detail.files.len()),
                        |p, range, _, cx| {
                            let data = &p.shared.model.read(cx).detail;
                            range
                                .filter_map(|i| {
                                    let file = data.files.get(i)?;
                                    let path = file.path.clone();
                                    let b = Button::new(("remote-file", i), path.clone())
                                        .disabled(file.is_dir)
                                        .full_width()
                                        .ghost()
                                        .on_click(cx.listener(move |p, _, _, cx| {
                                            p.shared.model.update(cx, |m, cx| {
                                                m.read_file(p.entry.repo.clone(), path.clone(), cx)
                                            });
                                        }));
                                    Some(
                                        row()
                                            .h(size::LIST_ROW)
                                            .overflow_hidden()
                                            .debug_selector(move || format!("market-file-{i}"))
                                            .child(
                                                ui::with_tooltip(
                                                    ("remote-file-path", i),
                                                    file.path.clone().into(),
                                                    b,
                                                )
                                                .flex_1()
                                                .min_w_0(),
                                            ),
                                    )
                                })
                                .collect()
                        },
                    )
                    .size_full(),
                ),
            );
        }
        let installed = model.community.installed.get(&key);
        let button = Button::new(
            "import-skill",
            t(if installed.is_some() || self.entry.installed {
                k::installed
            } else {
                k::skillsShAddToCentral
            }),
        )
        .primary()
        .loading(model.community.installing.contains(&key))
        .disabled(
            self.entry.installed
                || installed.is_some()
                || model.community.installing.contains(&key),
        )
        .on_click(cx.listener(|p, _, w, cx| install(&p.shared, p.entry.clone(), w, cx)));
        aside = aside.child(tagged("market-install", button));
        if let Some(id) = installed {
            aside = aside.child(self.shared.setup(vec![id.clone()], cx));
        }
        row()
            .size_full()
            .min_w_0()
            .p(spacing::XL)
            .gap(spacing::LG)
            .child(body.min_w_0())
            .child(
                div()
                    .id("market-detail-metadata")
                    .w(size::DETAIL_ASIDE)
                    .h_full()
                    .flex_shrink_0()
                    .min_w_0()
                    .bg(tokens.modal_card_surface())
                    .border_1()
                    .border_color(hairline)
                    .rounded(theme::tokens::radius::CARD)
                    .p(spacing::LG)
                    .overflow_y_scroll()
                    .child(aside),
            )
    }
}
