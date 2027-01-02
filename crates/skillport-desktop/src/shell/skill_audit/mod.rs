//! Read-only GPUI Skill Audit workbench (SkillPort 2.11, SA-04).
//!
//! Observes `SkillAuditModel` and `TargetModel`, enforces the Local-only guard,
//! and coordinates responsive split (`>= 940 px`) vs narrow single-pane layout.
//!
//! Clean extension hooks (`toast_bottom_offset`, `header_secondary_actions`,
//! `inspector_actions`) are reserved for Wave 3 (SA-05).

mod archive_dialog;
mod columns;
mod export;
mod filters;
mod inspector;
mod kpi;
mod page;
mod review_dialog;
mod review_reasons;
mod staging_dock;
mod table;

use std::sync::Arc;

use gpui::{
    div, AnyElement, App, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Role, ScrollHandle, ScrollStrategy, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
};
use skillport_core::services::skill_audit::{
    AuditIssueKind, AuditSkillItem, SkillAuditReport, SkillVisibility,
};

use crate::{
    i18n::{keys::skillAudit as k, t, t_with, CurrentLanguage},
    models::{
        skill_audit::{is_target_local, SkillAuditModel},
        target::TargetModel,
    },
    theme::{
        self,
        tokens::{radius, size, skill_audit as geo, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, InputEvent, InputState, Tone, VirtualListScrollHandle},
    views::skill_audit::{
        self as view, format::format_count, layout, AuditFilter, AuditSort, Order,
    },
};

pub(super) struct Page {
    pub(super) model: Entity<SkillAuditModel>,
    pub(super) target: Entity<TargetModel>,
    visible: bool,
    width: Pixels,
    pub(super) snapshot: Option<Arc<SkillAuditReport>>,
    pub(super) filter: AuditFilter,
    pub(super) order: Order<AuditSort>,
    pub(super) rows: Vec<usize>,
    pub(super) selected_key: Option<String>,
    pub(super) active_row: Option<usize>,
    pub(super) narrow_inspector_open: bool,
    saved_page_scroll: Option<Point<Pixels>>,
    saved_list_row: Option<usize>,
    pub(super) instructions_expanded: bool,
    pub(super) search_input: Entity<InputState>,
    pub(super) page_scroll: ScrollHandle,
    pub(super) list_scroll: VirtualListScrollHandle,
    pub(super) inspector_scroll: ScrollHandle,
    pub(super) fixed: ui::FixedRows,
    pub(super) list_focus: FocusHandle,
    pub(super) close_inspector_focus: FocusHandle,
    pub(super) review_trigger_focus: FocusHandle,
    pub(super) archive_trigger_focus: FocusHandle,
    pub(super) dock_measured: Pixels,
    pub(super) copied_prompt_key: Option<String>,
    pub(super) exporting: Option<Task<()>>,
}

pub(super) fn stack() -> Div {
    div().flex().flex_col().min_w_0().gap(spacing::SM)
}

pub(super) fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .min_w_0()
        .gap(spacing::SM)
}

pub(super) fn card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .shadow_none()
        .p(spacing::LG)
        .gap(spacing::MD)
}

pub(super) fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text.into())
}

pub(super) fn spoken(id: &'static str, role: Role, text: SharedString) -> Stateful<Div> {
    let area = div()
        .id(id)
        .debug_selector(move || id.into())
        .role(role)
        .child(text.clone());
    match role {
        Role::Label => area.aria_value(text),
        _ => area.aria_label(text),
    }
}

pub(super) fn rows_area() -> Div {
    div()
        .relative()
        .flex_1()
        .min_h(columns::row_height() * geo::LIST_MIN_ROWS)
}

pub(super) fn cover(inner: impl IntoElement) -> Div {
    div().absolute().size_full().child(inner)
}

pub(super) fn visibility_label(vis: SkillVisibility) -> SharedString {
    t(match vis {
        SkillVisibility::Automatic => k::visibility::automatic,
        SkillVisibility::NameOnly => k::visibility::nameOnly,
        SkillVisibility::Conditional => k::visibility::conditional,
        SkillVisibility::ManualOnly => k::visibility::manualOnly,
        SkillVisibility::DisabledByHost => k::visibility::disabledByHost,
    })
}

pub(super) fn visibility_tone(vis: SkillVisibility) -> Tone {
    match vis {
        SkillVisibility::Automatic => Tone::Success,
        SkillVisibility::NameOnly => Tone::Info,
        SkillVisibility::Conditional => Tone::Secondary,
        SkillVisibility::ManualOnly => Tone::Neutral,
        SkillVisibility::DisabledByHost => Tone::Warning,
    }
}

pub(super) fn issue_name(kind: AuditIssueKind) -> SharedString {
    t(match kind {
        AuditIssueKind::Stale => k::issueNames::stale,
        AuditIssueKind::HeavyCatalog => k::issueNames::heavyCatalog,
        AuditIssueKind::HeavyBody => k::issueNames::heavyBody,
        AuditIssueKind::HeavyDisk => k::issueNames::heavyDisk,
        AuditIssueKind::DuplicateOrShadow => k::issueNames::duplicateOrShadow,
        AuditIssueKind::BrokenOrLeftover => k::issueNames::brokenOrLeftover,
    })
}

pub(super) fn issue_tone(kind: AuditIssueKind) -> Tone {
    match kind {
        AuditIssueKind::BrokenOrLeftover | AuditIssueKind::HeavyCatalog => Tone::Danger,
        AuditIssueKind::DuplicateOrShadow
        | AuditIssueKind::HeavyDisk
        | AuditIssueKind::HeavyBody => Tone::Warning,
        AuditIssueKind::Stale => Tone::Neutral,
    }
}

pub(super) fn token_est_label(tokens: i64) -> SharedString {
    t_with(k::tokenEstimateShort, &[("count", &format_count(tokens))])
}

impl Page {
    pub(super) fn new(
        model: Entity<SkillAuditModel>,
        target: Entity<TargetModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = ui::input_state(t(k::filters::searchPlaceholder), window, cx);
        cx.subscribe(&search_input, |page, field, event, cx| {
            if matches!(event, InputEvent::Change) {
                page.filter.query = field.read(cx).value().to_string();
                page.reproject(cx);
            }
        })
        .detach();
        cx.observe_global_in::<CurrentLanguage>(window, |page, window, cx| {
            page.search_input.update(cx, |input, cx| {
                input.set_placeholder(t(k::filters::searchPlaceholder), window, cx)
            });
            cx.notify();
        })
        .detach();
        cx.observe_in(&model, window, |page, model, window, cx| {
            let next = model.read(cx).report().cloned();
            let changed = match (&page.snapshot, &next) {
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                (None, None) => false,
                _ => true,
            };
            if model.read(cx).staged_count() == 0 {
                page.dock_measured = Pixels::ZERO;
            }
            page.sync_toast_offset(window, cx);
            if changed {
                page.snapshot = next;
                page.copied_prompt_key = None;
                page.sync_filters_to_snapshot();
                page.reproject(cx);
            } else {
                cx.notify();
            }
        })
        .detach();
        cx.observe(&target, |page, _, cx| {
            page.sync_target(cx);
        })
        .detach();
        let mut page = Self {
            model,
            target,
            visible: false,
            width: Pixels::ZERO,
            snapshot: None,
            filter: AuditFilter::default(),
            order: Order::by(AuditSort::Catalog),
            rows: Vec::new(),
            selected_key: None,
            active_row: None,
            narrow_inspector_open: false,
            saved_page_scroll: None,
            saved_list_row: None,
            instructions_expanded: false,
            search_input,
            page_scroll: ScrollHandle::new(),
            list_scroll: VirtualListScrollHandle::new(),
            inspector_scroll: ScrollHandle::new(),
            fixed: ui::FixedRows::new(size::LIST_ROW),
            list_focus: cx.focus_handle().tab_stop(true),
            close_inspector_focus: cx.focus_handle().tab_stop(true),
            review_trigger_focus: cx.focus_handle().tab_stop(true),
            archive_trigger_focus: cx.focus_handle().tab_stop(true),
            dock_measured: Pixels::ZERO,
            copied_prompt_key: None,
            exporting: None,
        };
        page.sync_target(cx);
        page
    }

    /// Secondary header actions (Archive History drawer & Export Report menu).
    pub(super) fn header_secondary_actions(
        &self,
        local: bool,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        if !local {
            return Vec::new();
        }
        let archives_btn = div()
            .debug_selector(|| "audit-open-archives".into())
            .child(
                ui::Button::new("audit-open-archives-btn", t(k::archive::button))
                    .ghost()
                    .icon(ui::IconName::FolderOpen)
                    .track_focus(&self.archive_trigger_focus)
                    .on_click(cx.listener(|page, _, window, cx| {
                        page.archive_trigger_focus.focus(window, cx);
                        archive_dialog::open_archive_dialog(page.model.clone(), window, cx);
                    })),
            )
            .into_any_element();
        vec![archives_btn, self.export_menu(cx)]
    }

    pub(super) fn layout(&mut self, visible: bool, width: Pixels, cx: &mut Context<Self>) {
        let entered = !self.visible && visible;
        self.visible = visible;
        let width_changed = width != self.width;
        if width_changed {
            self.width = width;
            if self.split() && self.narrow_inspector_open {
                self.narrow_inspector_open = false;
                if let Some(at) = self.saved_page_scroll.take() {
                    self.page_scroll.set_offset(at);
                }
            }
        }
        if entered {
            self.sync_target(cx);
        } else if visible && width_changed {
            cx.notify();
        }
    }

    fn sync_target(&mut self, cx: &mut Context<Self>) {
        let local = is_target_local(&self.target, cx);
        self.model.update(cx, |m, cx| {
            m.set_local(local, cx);
            if local && self.visible {
                m.ensure_loaded(cx);
            }
        });
        if !local {
            self.snapshot = None;
            self.rows.clear();
            self.selected_key = None;
            self.active_row = None;
            self.narrow_inspector_open = false;
            self.saved_page_scroll = None;
            self.saved_list_row = None;
            self.dock_measured = Pixels::ZERO;
            self.copied_prompt_key = None;
            self.exporting = None;
        }
        cx.notify();
    }

    fn sync_filters_to_snapshot(&mut self) {
        let Some(report) = &self.snapshot else {
            return;
        };
        if let Some(agent_id) = &self.filter.agent_id {
            if !report.agents.iter().any(|a| a.agent_id == *agent_id) {
                self.filter.agent_id = None;
            }
        }
    }

    pub(super) fn reproject(&mut self, cx: &mut Context<Self>) {
        let Some(report) = &self.snapshot else {
            self.rows.clear();
            self.active_row = None;
            self.selected_key = None;
            cx.notify();
            return;
        };
        self.rows = view::project_skills(&report.skills, &self.filter, self.order);
        let preserved = self.selected_key.as_deref().and_then(|key| {
            self.rows
                .iter()
                .position(|&idx| report.skills[idx].display_key == key)
        });
        match preserved {
            Some(pos) => self.active_row = Some(pos),
            None => {
                self.active_row = (!self.rows.is_empty()).then_some(0);
                self.selected_key = self
                    .rows
                    .first()
                    .map(|&idx| report.skills[idx].display_key.clone());
                if self.rows.is_empty() {
                    self.narrow_inspector_open = false;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn content_w(&self) -> Pixels {
        layout::content_w(self.width)
    }

    pub(super) fn split(&self) -> bool {
        layout::is_split(self.content_w())
    }

    pub(super) fn aside_w(&self) -> Pixels {
        layout::aside_w(self.content_w())
    }

    pub(super) fn list_w(&self) -> Pixels {
        layout::list_w(self.content_w())
    }

    pub(super) fn selected_item(&self) -> Option<&AuditSkillItem> {
        let report = self.snapshot.as_ref()?;
        let key = self.selected_key.as_deref()?;
        report.skills.iter().find(|s| s.display_key == key)
    }

    pub(super) fn select_row(
        &mut self,
        row_idx: usize,
        open_narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(&skill_idx) = self.rows.get(row_idx) else {
            return;
        };
        let Some(report) = &self.snapshot else {
            return;
        };
        let key = report.skills[skill_idx].display_key.clone();
        self.active_row = Some(row_idx);
        if self.selected_key.as_deref() != Some(key.as_str()) {
            self.selected_key = Some(key);
            self.copied_prompt_key = None;
            self.inspector_scroll = ScrollHandle::new();
        }
        if open_narrow && !self.split() {
            self.saved_page_scroll = Some(self.page_scroll.offset());
            self.saved_list_row = Some(row_idx);
            self.narrow_inspector_open = true;
            self.close_inspector_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn close_narrow_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.narrow_inspector_open {
            return;
        }
        self.narrow_inspector_open = false;
        if let Some(at) = self.saved_page_scroll.take() {
            self.page_scroll.set_offset(at);
        }
        let restore_row = self
            .selected_key
            .as_deref()
            .and_then(|key| {
                self.snapshot.as_ref().and_then(|r| {
                    self.rows
                        .iter()
                        .position(|&idx| r.skills[idx].display_key == key)
                })
            })
            .or(self.saved_list_row.take())
            .filter(|&row_idx| row_idx < self.rows.len());
        if let Some(row_idx) = restore_row {
            self.active_row = Some(row_idx);
            self.list_scroll
                .scroll_to_item(row_idx, ScrollStrategy::Nearest);
        }
        self.list_focus.focus(window, cx);
        cx.notify();
    }
}
