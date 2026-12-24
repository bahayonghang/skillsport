//! The optional columns of a List row. A scenario declares the ones it fills
//! ([`Scenario::LIST_COLUMNS`]); no other column takes any room.
//!
//! The rows of one list share their columns, so rows with and without a value
//! line up. When the list is too narrow for every column, the least important
//! ones go first, for all rows at once ([`fit`]). Central alone keeps its own
//! rule, where one grid column of width shows status or dots per row
//! ([`central`]).
//!
//! A new column needs a [`ListColumn`] variant, its width, its place in the
//! drop order and its drawing in [`column`].

use gpui::{
    div, AnyElement, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
};

use super::super::tooltip::flat_tooltip;
use super::model::{CardModel, Stat, MAX_TAGS};
use super::render::{chip, dots, tag_chips};
use super::scenario::Scenario;
use crate::theme::tokens::{skill_card as geo, spacing, Tokens};
use crate::theme::typography::{FontScale, TextRole, TypographyExt as _};

/// An optional List column, in no particular order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListColumn {
    Tags,
    /// Install dots.
    Installs,
    Status,
    /// Calls in the last 30 days.
    Recent,
    /// Rank and calls over all recorded history.
    Rank,
}

impl ListColumn {
    /// Width at 100% font scale.
    fn base_width(self) -> Pixels {
        match self {
            ListColumn::Tags => geo::TAGS_W,
            ListColumn::Installs => geo::DOTS_W,
            ListColumn::Status => geo::STATUS_W,
            ListColumn::Recent => geo::RECENT_W,
            ListColumn::Rank => geo::RANK_W,
        }
    }

    /// A narrow list drops the column with the lowest value first.
    fn importance(self) -> u8 {
        match self {
            ListColumn::Tags => 0,
            ListColumn::Recent => 1,
            ListColumn::Installs => 2,
            // The default order of a platform list.
            ListColumn::Rank => 3,
            ListColumn::Status => 4,
        }
    }
}

/// The columns one row draws, with their widths.
pub(super) type RowColumns = Vec<(ListColumn, Pixels)>;

/// The declared columns that leave the name enough room in a list `width`
/// wide whose rows have `actions` action slots.
pub(super) fn fit(
    declared: &[ListColumn],
    width: Pixels,
    actions: usize,
    scale: FontScale,
) -> RowColumns {
    let mut columns: RowColumns = declared
        .iter()
        .map(|column| (*column, column.base_width() * scale.factor()))
        .collect();
    let fixed = spacing::ROW_X * 2.
        + (spacing::XL + spacing::SM)
        + (actions_width(actions) + spacing::SM)
        + geo::IDENTITY_MIN_W * scale.factor();
    let taken = |columns: &RowColumns| {
        columns
            .iter()
            .fold(fixed, |sum, (_, width)| sum + *width + spacing::SM)
    };
    while taken(&columns) > width {
        let Some(least) = (0..columns.len()).min_by_key(|i| columns[*i].0.importance()) else {
            break;
        };
        columns.remove(least);
    }
    columns
}

/// Central's columns for a list that fits `grid_columns` cards side by side.
/// Fixed widths; the narrowest layout shows the status when there is one and
/// the install dots otherwise, so its rows need not line up.
pub(super) fn central(grid_columns: usize, has_status: bool) -> RowColumns {
    let compact = grid_columns == 1;
    [
        (ListColumn::Tags, grid_columns >= 3),
        (ListColumn::Installs, !compact || !has_status),
        (ListColumn::Status, !compact || has_status),
    ]
    .into_iter()
    .filter(|(_, shown)| *shown)
    .map(|(column, _)| (column, column.base_width()))
    .collect()
}

/// The columns of a card drawn outside a list: all of them.
pub(super) fn all<S: Scenario>(scale: FontScale) -> RowColumns {
    let scale = if S::FIXED_COLUMNS {
        FontScale::DEFAULT
    } else {
        scale
    };
    S::LIST_COLUMNS
        .iter()
        .map(|column| (*column, column.base_width() * scale.factor()))
        .collect()
}

/// Room for `slots` action buttons.
pub(super) fn actions_width(slots: usize) -> Pixels {
    geo::ACTION_SLOT * slots as f32 + geo::ACTION_GAP * slots.saturating_sub(1) as f32
}

/// One column of a row; empty when the card has no value for it.
pub(super) fn column<A>(
    column: ListColumn,
    width: Pixels,
    model: &CardModel<A>,
    tokens: &Tokens,
) -> AnyElement {
    let slot = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::XS)
        .w(width)
        .flex_shrink_0();
    let key = model.key.clone();
    match column {
        ListColumn::Tags => {
            let max_w = geo::TAG_MAX_W * (width / geo::TAGS_W);
            slot.overflow_hidden()
                .children(tag_chips(model, MAX_TAGS, max_w, tokens))
        }
        // Not clipped: a long count runs into the gap behind the column.
        ListColumn::Installs => slot.children(dots(model, tokens)),
        ListColumn::Status => {
            slot.overflow_hidden()
                .children(model.status.as_ref().map(|status| {
                    chip("status", status, width, tokens)
                        .debug_selector(move || format!("skill-card-status-{key}"))
                }))
        }
        ListColumn::Recent => slot.overflow_hidden().children(recent(model, tokens)),
        ListColumn::Rank => slot.overflow_hidden().children(rank(model, tokens)),
    }
    .into_any_element()
}

pub(super) fn recent<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<Stateful<gpui::Div>> {
    let stat = model.recent.as_ref()?;
    Some(usage("recent", &model.key, stat, tokens))
}

pub(super) fn rank<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<Stateful<gpui::Div>> {
    let stat = model.rank.as_ref()?;
    Some(usage("rank", &model.key, stat, tokens))
}

/// A usage figure. Without a record it stays muted; the tooltip and the
/// accessible name say what it covers.
fn usage(
    part: &'static str,
    key: &SharedString,
    stat: &Stat,
    tokens: &Tokens,
) -> Stateful<gpui::Div> {
    let key = key.clone();
    let tip = stat.tooltip.clone();
    div()
        .id(part)
        .debug_selector(move || format!("skill-card-{part}-{key}"))
        .role(Role::Label)
        .aria_label(tip.clone())
        .min_w_0()
        .truncate()
        .text_role(TextRole::Meta)
        .text_color(if stat.recorded {
            tokens.ink
        } else {
            tokens.muted
        })
        .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
        .child(stat.label.clone())
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn a_figure_without_a_record_is_muted() {
        use super::super::model::{rank_stat, recent_stat};
        use super::super::LifetimeUsage;
        use crate::i18n::Language;
        let tokens = Tokens::light();
        let color = |stat: Stat| {
            usage("rank", &"key".into(), &stat, &tokens)
                .style()
                .text
                .color
        };
        let used = |rank, count| rank_stat(LifetimeUsage { rank, count }, Language::En);
        assert_ne!(tokens.ink, tokens.muted);
        assert_eq!(color(recent_stat(3, Language::En)), Some(tokens.ink.into()));
        assert_eq!(color(used(Some(2), 41)), Some(tokens.ink.into()));
        assert_eq!(
            color(recent_stat(0, Language::En)),
            Some(tokens.muted.into())
        );
        assert_eq!(color(used(None, 0)), Some(tokens.muted.into()));
    }

    fn kinds(columns: &RowColumns) -> Vec<ListColumn> {
        columns.iter().map(|(column, _)| *column).collect()
    }

    #[test]
    fn a_narrow_list_drops_recent_calls_before_the_rank() {
        use ListColumn::{Rank, Recent};
        let at = |width, percent| {
            let scale = FontScale::from_percent(percent).unwrap();
            kinds(&fit(&[Recent, Rank], px(width), 2, scale))
        };
        assert_eq!(at(1200., 100), [Recent, Rank]);
        assert_eq!(at(548., 100), [Recent, Rank]);
        assert_eq!(at(547., 100), [Rank]);
        assert_eq!(at(428., 100), [Rank]);
        assert_eq!(at(427., 100), []);
        assert_eq!(at(800., 150), [Recent, Rank]);
        assert_eq!(at(548., 150), []);
    }

    #[test]
    fn a_narrow_list_keeps_the_status_longest() {
        use ListColumn::{Installs, Status};
        let at = |width| kinds(&fit(&[Installs, Status], px(width), 2, FontScale::DEFAULT));
        assert_eq!(at(700.), [Installs, Status]);
        assert_eq!(at(500.), [Status]);
        assert_eq!(at(400.), []);
    }
}
