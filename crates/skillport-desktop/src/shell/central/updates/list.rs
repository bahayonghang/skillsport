//! List region of the Update Center: one card surface behind the rows or the
//! empty state, so spare dialog space reads as the list area.
//!
//! On short windows with large text the strips above can leave no room for the
//! list. The region then keeps one full row and the dialog body scrolls.

use super::*;
use crate::theme::tokens::radius;

pub(super) type Sizes = Rc<Vec<gpui::Size<Pixels>>>;

/// 措辞、字体或内容宽度变化时丢弃已测行高。宽度与下方实际列表卡片一致。
pub(super) struct Measure {
    width: Pixels,
    fonts: Arc<theme::typography::FontSet>,
    language: i18n::Language,
}

impl Measure {
    pub fn new(window: &Window) -> Self {
        let panel = ui::clamp_dialog_size(window.viewport_size(), size::UPDATE_DIALOG_W, None);
        Self {
            width: panel.width - (spacing::XL + spacing::MD + size::HAIRLINE * 2.) * 2.,
            fonts: theme::typography::fonts(),
            language: i18n::language(),
        }
    }

    pub fn same_as(&self, other: &Self) -> bool {
        self.width == other.width
            && self.language == other.language
            && Arc::ptr_eq(&self.fonts, &other.fonts)
    }

    pub fn height(&self, body: Div, window: &mut Window, cx: &mut App) -> Pixels {
        use gpui::AvailableSpace::{Definite, MaxContent};
        body.w(self.width)
            .into_any_element()
            .layout_as_root(gpui::size(Definite(self.width), MaxContent), window, cx)
            .height
            .ceil()
    }
}

/// 确认与重置预览的标题、路径各占一行；大字号下按栅格向上取整。
pub(super) fn preview_row_height() -> Pixels {
    let line = |role: TextRole| role.scaled_size() * role.line_height();
    let height = line(TextRole::Body) + spacing::XS + line(TextRole::Meta);
    size::UPDATE_AUX_ROW_H.max(spacing::XS * (height / spacing::XS).ceil())
}

fn card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .debug_selector(|| "update-list-surface".into())
        .flex()
        .flex_col()
        .w_full()
        .overflow_hidden()
        .px(spacing::MD)
        .rounded(radius::WELL)
        .border_1()
        .border_color(tokens.surface_hairline(tokens.dialog_ground()))
        .bg(tokens.modal_card_surface())
}

fn region(id: &'static str) -> Div {
    div()
        .debug_selector(move || id.into())
        .flex()
        .flex_col()
        .w_full()
        .px(spacing::XL)
        .pb(spacing::SM)
}

/// A virtual list that fills the space between the top strips and the footer.
pub(super) fn list_region(id: &'static str, list: impl IntoElement, cx: &App) -> Div {
    region(id)
        .flex_1()
        .min_h(size::UPDATE_LIST_MIN_H)
        .child(card(cx).flex_1().min_h_0().child(list))
}

impl Center {
    /// The selected bucket has no rows. Only a check proves that there is
    /// nothing to do: a stored inventory is just as empty after Clear or before
    /// the first check.
    pub(super) fn empty_bucket(&self, review: &Review, cx: &Context<Self>) -> Div {
        let checked = self.origin.proves_clean();
        let has_items = review.first_nonempty().is_some();
        let (title, guide) = if has_items || (review.repository && !checked) {
            let label = t(if self.tab == Tab::Orphans {
                u::orphansComingSoon
            } else {
                u::tabEmpty
            });
            (label, false)
        } else if checked {
            (t(u::emptyAllClean), false)
        } else {
            (t(u::emptyNoRecord), true)
        };
        let selector = format!("update-empty:{title}");
        let mut empty = ui::EmptyState::new("update-empty", title);
        if guide {
            empty = empty.description(t(u::emptyNoRecordHint)).action(tagged(
                "empty-start-check",
                Button::new("empty-start-check", t(mode::confirm))
                    .disabled(self.is_locked())
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::Refresh, w, cx))),
            ));
        }
        region("update-inventory-list")
            .flex_grow(1.)
            .flex_shrink_0()
            .child(
                card(cx)
                    .flex_grow(1.)
                    .justify_center()
                    .child(div().debug_selector(move || selector.clone()).child(empty)),
            )
    }
}
