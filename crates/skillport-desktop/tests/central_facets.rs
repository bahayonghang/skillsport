//! Mounted `CentralPage` Facet sidebar integration suite (#142 / 2.2 UI-05):
//! verifies recessed pane geometry, Collapse/Expand all + Pin controls, bar-free
//! local selection, Badge-Count Decoupling (0 vs > 0), GitHub 3-level tree with
//! 1 px guides vs Local 2-level list, empty/active search behavior, and
//! conditional hover/keyboard-focus overflow menus with zero label width jitter.

mod support;

use std::path::Path;

use gpui::{point, px, size, Modifiers, TestAppContext, VisualTestContext};
use skillport_core::{db, operations, runtime, services, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::settings::{SettingsDeps, SettingsModel};
use skillport_desktop::shell::facet_panel::FacetPanelState;
use skillport_desktop::shell::route::Route;
use skillport_desktop::theme::tokens::size as token_size;
use skillport_desktop::ui::{Button, FacetSectionTier};
use support::shell::{mount_shell_with, settle, ShellOptions};
use support::ui::{bounds, click, modal_ids, press, redraw};

fn wait_for(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..240 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {tag}, open modals {:?}", modal_ids(cx));
}

fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait_for(cx, tag);
    let center = cx.debug_bounds(tag).unwrap().center();
    click(cx, center.x, center.y);
}

fn hover_tag(cx: &mut VisualTestContext, tag: &'static str) {
    wait_for(cx, tag);
    let center = cx.debug_bounds(tag).unwrap().center();
    cx.simulate_mouse_move(center, None, Modifiers::default());
    redraw(cx);
}

fn leak_tag(tag: String) -> &'static str {
    Box::leak(tag.into_boxed_str())
}

async fn seed_agents(state: &skillport_core::AppState, root: &Path) {
    for agent in db::get_all_agents(&state.db).await.unwrap() {
        let dir = if agent.id == "central" {
            root.join("central")
        } else {
            root.join("platforms").join(&agent.id)
        };
        test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
    }
}

#[gpui::test]
fn facet_pane_geometry_header_controls_dividers_and_bar_free_selection(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            seed_agents(&state, &root).await;
            for id in ["alpha", "beta"] {
                test_support::seed_central_skill(
                    &state.db,
                    &root.join("central").join(id),
                    id,
                    "Fixture skill",
                )
                .await;
            }
            let update: db::SkillUpdateState = serde_json::from_value(serde_json::json!({
                "skill_id": "beta",
                "source_type": "manual",
                "status": "update_available"
            }))
            .unwrap();
            db::upsert_skill_update_state(&state.db, &update)
                .await
                .unwrap();
            state
        }))
        .unwrap();
    assert!(core.install(state));

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            ..Default::default()
        },
    );
    cx.simulate_resize(size(px(1400.), px(960.)));
    wait_for(cx, "skill-card-alpha");
    wait_for(cx, "central-facets");

    // Recessed pane uses the tightened 216 px width (`size::FACET_PANEL_W`).
    let facets = bounds(cx, "central-facets");
    assert_eq!(facets.size.width, token_size::FACET_PANEL_W);

    // Header puts labeled Collapse-all on the left and dedicated 32 px Pin button on the right.
    let collapse = bounds(cx, "facet-collapse-all");
    let pin = bounds(cx, "central-pin-facets");
    assert!(
        collapse.left() >= facets.left() && collapse.right() <= pin.left(),
        "collapse-all must sit to the left of pin: collapse={collapse:?}, pin={pin:?}"
    );
    assert!(
        pin.right() <= facets.right() && pin.size.width == token_size::CONTROL_H,
        "pin must be a 32 px square icon button inside facets: pin={pin:?}, facets={facets:?}"
    );

    // All four major sections are separated vertically by crisp 1 px dividers.
    let smart = bounds(cx, "central-facet-section-smart");
    let div0 = bounds(cx, "central-facet-divider-0");
    let saved = bounds(cx, "central-facet-section-saved");
    let div1 = bounds(cx, "central-facet-divider-1");
    let tags = bounds(cx, "central-facet-section-tags");
    let div2 = bounds(cx, "central-facet-divider-2");
    let repos = bounds(cx, "central-facet-section-repos");
    assert_eq!(div0.size.height, token_size::HAIRLINE);
    assert_eq!(div1.size.height, token_size::HAIRLINE);
    assert_eq!(div2.size.height, token_size::HAIRLINE);
    assert!(smart.bottom() < div0.top() && div0.bottom() < saved.top());
    assert!(saved.bottom() < div1.top() && div1.bottom() < tags.top());
    assert!(tags.bottom() < div2.top() && div2.bottom() < repos.top());

    // Default unfiltered state: `All skills` is active, `All repositories` stays calm/neutral.
    wait_for(cx, "central-facet-all-active");
    wait_for(cx, "central-facet-repo-all");
    assert!(
        cx.debug_bounds("central-facet-repo-all-active").is_none(),
        "All repositories must remain calm/neutral when no repo filter is active"
    );

    // Activating Updates moves local-filter highlight off `All skills` onto `Updates available`.
    tap(cx, "central-facet-updates");
    wait_for(cx, "central-facet-updates-active");
    assert!(cx.debug_bounds("central-facet-all-active").is_none());

    // Clicking `All skills` resets filters back.
    tap(cx, "central-facet-all");
    wait_for(cx, "central-facet-all-active");
    assert!(cx.debug_bounds("central-facet-updates-active").is_none());

    // Collapse all folds all four top-level groups; clicking again expands them back.
    tap(cx, "facet-collapse-all");
    redraw(cx);
    assert!(cx.debug_bounds("central-facet-all").is_none());
    assert!(cx.debug_bounds("central-facet-repo-all").is_none());
    tap(cx, "facet-collapse-all");
    wait_for(cx, "central-facet-all");
    wait_for(cx, "central-facet-repo-all");

    // Pin toggle persists setting on and off.
    tap(cx, "central-pin-facets");
    settle(cx, |cx| h.settings.read(cx).central_sidebar_pinned());
    tap(cx, "central-pin-facets");
    settle(cx, |cx| !h.settings.read(cx).central_sidebar_pinned());
}

#[gpui::test]
fn actionable_smart_badges_show_pills_only_when_positive_and_fall_back_at_zero(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();

    // Case 1: zero updates and zero AI reviews -> no capsule pills rendered.
    let dir_zero = tempfile::tempdir().unwrap();
    let root_zero = dir_zero.path().to_path_buf();
    let core_zero = CoreState::pending();
    let state_zero = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            seed_agents(&state, &root_zero).await;
            test_support::seed_central_skill(
                &state.db,
                &root_zero.join("central/calm"),
                "calm",
                "Up to date skill",
            )
            .await;
            state
        }))
        .unwrap();
    assert!(core_zero.install(state_zero));
    {
        let (_h, cx) = mount_shell_with(
            cx,
            ShellOptions {
                central_core: Some(core_zero),
                ..Default::default()
            },
        );
        tap(cx, "central-facets-toggle");
        wait_for(cx, "central-facet-updates");
        wait_for(cx, "central-facet-ai-review");
        assert!(
            cx.debug_bounds("central-facet-updates-badge").is_none(),
            "zero updates must render muted text without a capsule pill"
        );
        assert!(
            cx.debug_bounds("central-facet-ai-review-badge").is_none(),
            "zero AI review items must render muted text without a capsule pill"
        );
    }

    // Case 2: positive updates and AI review queue -> semantic capsule pills appear even when active.
    let dir_pos = tempfile::tempdir().unwrap();
    let root_pos = dir_pos.path().to_path_buf();
    let core_pos = CoreState::pending();
    let state_pos = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            seed_agents(&state, &root_pos).await;
            test_support::seed_central_skill(
                &state.db,
                &root_pos.join("central/pending"),
                "pending",
                "Skill with update and AI review",
            )
            .await;
            let update: db::SkillUpdateState = serde_json::from_value(serde_json::json!({
                "skill_id": "pending",
                "source_type": "manual",
                "status": "update_available"
            }))
            .unwrap();
            db::upsert_skill_update_state(&state.db, &update)
                .await
                .unwrap();
            let tag = db::create_skill_tag(&state.db, "ai-suggested", None, None)
                .await
                .unwrap();
            db::replace_pending_ai_tag_reviews(
                &state.db,
                "pending",
                &[db::PendingAiTagReviewInput {
                    tag_id: tag.id,
                    confidence: 0.92,
                    reason: "Matched fixture".into(),
                    proposed_name: None,
                    proposed_description: None,
                }],
            )
            .await
            .unwrap();
            state
        }))
        .unwrap();
    assert!(core_pos.install(state_pos));
    {
        let (_h, cx) = mount_shell_with(
            cx,
            ShellOptions {
                central_core: Some(core_pos),
                ..Default::default()
            },
        );
        tap(cx, "central-facets-toggle");
        wait_for(cx, "central-facet-updates-badge");
        wait_for(cx, "central-facet-ai-review-badge");

        // Pills remain rendered cleanly when the row itself becomes active.
        tap(cx, "central-facet-updates");
        wait_for(cx, "central-facet-updates-active");
        wait_for(cx, "central-facet-updates-badge");

        tap(cx, "central-facet-ai-review");
        wait_for(cx, "central-facet-ai-review-active");
        wait_for(cx, "central-facet-ai-review-badge");
    }
}

#[gpui::test]
fn repository_tree_github_three_level_local_two_level_and_search_branches(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let core = CoreState::pending();
    let (state, unknown_id) = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            seed_agents(&state, &root).await;
            for id in ["alpha", "beta", "gamma", "delta"] {
                test_support::seed_central_skill(
                    &state.db,
                    &root.join("central").join(id),
                    id,
                    "Repo tree fixture",
                )
                .await;
            }
            let gh_match = db::create_or_update_skill_repository(
                &state.db,
                Some("gh-skills"),
                "anthropics/skills",
                "github",
                Some("anthropics"),
                Some("skills"),
                Some("main"),
                None,
                false,
            )
            .await
            .unwrap();
            let gh_other = db::create_or_update_skill_repository(
                &state.db,
                Some("gh-other"),
                "custom/other",
                "github",
                Some("anthropics"),
                Some("other"),
                Some("main"),
                None,
                false,
            )
            .await
            .unwrap();
            let local_repo = db::create_or_update_skill_repository(
                &state.db,
                Some("local-tools"),
                "local-tools",
                "local",
                None,
                None,
                None,
                None,
                false,
            )
            .await
            .unwrap();
            let unknown = db::get_local_unknown_repository(&state.db).await.unwrap();
            db::assign_skills_to_repository(&state.db, &gh_match.id, &["alpha".into()], None)
                .await
                .unwrap();
            db::assign_skills_to_repository(&state.db, &gh_other.id, &["beta".into()], None)
                .await
                .unwrap();
            db::assign_skills_to_repository(&state.db, &local_repo.id, &["gamma".into()], None)
                .await
                .unwrap();
            db::assign_skills_to_repository(&state.db, &unknown.id, &["delta".into()], None)
                .await
                .unwrap();
            let update: db::SkillUpdateState = serde_json::from_value(serde_json::json!({
                "skill_id": "alpha",
                "source_type": "github",
                "status": "update_available"
            }))
            .unwrap();
            db::upsert_skill_update_state(&state.db, &update)
                .await
                .unwrap();
            (state, unknown.id)
        }))
        .unwrap();
    assert!(core.install(state));

    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            ..Default::default()
        },
    );
    cx.simulate_resize(size(px(1440.), px(1080.)));
    wait_for(cx, "skill-card-alpha");
    wait_for(cx, "central-facets");

    // Empty search pins `All repositories` (neutral) and non-zero `Unassigned source`
    // without duplicating the built-in unknown repository inside the tree.
    wait_for(cx, "central-facet-repo-all");
    wait_for(cx, "central-facet-repo-unassigned");
    assert!(cx.debug_bounds("central-facet-repo-all-active").is_none());
    let unknown_selector = leak_tag(format!("central-facet-repo-{unknown_id}"));
    assert!(
        cx.debug_bounds(unknown_selector).is_none(),
        "unknown repository must not duplicate inside the tree on empty search"
    );

    // GitHub 3-level tree: GitHub -> owner (right-aligned count) -> indented child + 1 px guide + dot.
    let github_hdr = bounds(cx, "central-facet-section-github");
    let owner_hdr = bounds(cx, "central-facet-owner-gh:anthropics");
    let owner_label = bounds(cx, "central-facet-owner-gh:anthropics-label");
    let owner_count = bounds(cx, "central-facet-owner-gh:anthropics-count");
    wait_for(cx, "central-facet-owner-gh:anthropics-count-2");
    let guide = bounds(cx, "central-facet-guide-gh:anthropics");
    let gh_child = bounds(cx, "central-facet-repo-gh-skills");
    wait_for(cx, "central-facet-repo-gh-skills-dot");
    wait_for(cx, "central-facet-repo-gh-other");

    assert!(github_hdr.bottom() <= owner_hdr.top());
    assert!(owner_hdr.bottom() <= gh_child.top());
    assert!(
        owner_count.left() >= owner_label.right(),
        "owner count must be right-aligned apart from label: label={owner_label:?}, count={owner_count:?}"
    );
    assert_eq!(guide.size.width, token_size::HAIRLINE);
    assert!(
        gh_child.left() >= owner_hdr.left() + token_size::TREE_INDENT,
        "GitHub child row must indent by TREE_INDENT: owner={owner_hdr:?}, child={gh_child:?}"
    );
    assert!(
        gh_child.left() > guide.right(),
        "GitHub child row must sit to the right of the 1 px tree guide"
    );

    // Owner header count tracks active Smart/tag filters to match the sum of visible child counts.
    tap(cx, "central-facet-updates");
    wait_for(cx, "central-facet-owner-gh:anthropics-count-1");
    tap(cx, "central-facet-all");
    wait_for(cx, "central-facet-owner-gh:anthropics-count-2");

    // Collapsing owner hides its repo children; expanding restores them.
    tap(cx, "central-facet-owner-gh:anthropics");
    redraw(cx);
    assert!(cx.debug_bounds("central-facet-repo-gh-skills").is_none());
    tap(cx, "central-facet-owner-gh:anthropics");
    wait_for(cx, "central-facet-repo-gh-skills");

    // Local 2-level list: Local sub-header -> indented child, never fabricating an owner tier.
    let local_hdr = bounds(cx, "central-facet-section-local");
    let local_child = bounds(cx, "central-facet-repo-local-tools");
    wait_for(cx, "central-facet-repo-local-tools-dot");
    assert!(local_hdr.bottom() <= local_child.top());
    assert!(local_child.left() >= local_hdr.left() + token_size::TREE_INDENT);
    assert!(cx.debug_bounds("central-facet-owner-local").is_none());
    assert!(cx.debug_bounds("central-facet-guide-local").is_none());

    // Selecting a specific repo highlights it and filters the skill list; clicking All resets.
    tap(cx, "central-facet-repo-gh-skills");
    wait_for(cx, "central-facet-repo-gh-skills-active");
    wait_for(cx, "skill-card-alpha");
    assert!(cx.debug_bounds("skill-card-gamma").is_none());

    tap(cx, "central-facet-repo-all");
    wait_for(cx, "skill-card-gamma");
    assert!(cx
        .debug_bounds("central-facet-repo-gh-skills-active")
        .is_none());
    assert!(cx.debug_bounds("central-facet-repo-all-active").is_none());

    // Active repository search hides pinned rows, shows matching rows, and renders empty hint.
    tap(cx, "central-repo-input");
    cx.simulate_input("local-tools");
    redraw(cx);
    assert!(cx.debug_bounds("central-facet-repo-all").is_none());
    assert!(cx.debug_bounds("central-facet-repo-unassigned").is_none());
    wait_for(cx, "central-facet-repo-local-tools");
    assert!(cx.debug_bounds("central-facet-repo-gh-skills").is_none());

    press(cx, "secondary-a");
    cx.simulate_input("no-matching-repo-xyz");
    wait_for(cx, "central-repo-search-empty");
}

#[gpui::test]
fn conditional_hover_focus_overflow_menus_no_empty_triggers_and_zero_width_jitter(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let core = CoreState::pending();
    let (state, tag_id, view_id) = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            seed_agents(&state, &root).await;
            test_support::seed_central_skill(
                &state.db,
                &root.join("central/alpha"),
                "alpha",
                "Overflow test skill",
            )
            .await;
            let gh = db::create_or_update_skill_repository(
                &state.db,
                Some("gh-skills"),
                "anthropics/skills",
                "github",
                Some("anthropics"),
                Some("skills"),
                Some("main"),
                None,
                false,
            )
            .await
            .unwrap();
            db::assign_skills_to_repository(&state.db, &gh.id, &["alpha".into()], None)
                .await
                .unwrap();
            let tag = db::create_skill_tag(&state.db, "workflow", None, None)
                .await
                .unwrap();
            db::assign_skill_tags(
                &state.db,
                &["alpha".into()],
                std::slice::from_ref(&tag.id),
                "manual",
                None,
                None,
            )
            .await
            .unwrap();
            let view = operations::saved_views::create_saved_view(
                &state,
                services::saved_views::CreateSavedViewInput {
                    name: "Quick view".into(),
                    query: "q=alpha".into(),
                    icon: None,
                    pinned: false,
                },
            )
            .await
            .unwrap();
            (state, tag.id, view.id)
        }))
        .unwrap();
    assert!(core.install(state));

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            ..Default::default()
        },
    );
    cx.simulate_resize(size(px(1440.), px(1080.)));
    wait_for(cx, "skill-card-alpha");
    wait_for(cx, "central-facets");

    // 1. Tag row with NO tag groups must NOT render any empty `...` trigger.
    let tag_row_sel = leak_tag(format!("central-facet-{tag_id}"));
    let tag_more_sel = leak_tag(format!("central-facet-more-tag-{tag_id}"));
    let tag_more_rev_sel = leak_tag(format!("central-facet-more-revealed-tag-{tag_id}"));
    let tag_label_sel = leak_tag(format!("central-facet-{tag_id}-label"));
    wait_for(cx, tag_row_sel);
    assert!(
        cx.debug_bounds(tag_more_sel).is_none(),
        "tag row with no assignable tag groups must never render an empty overflow trigger"
    );

    // 2. Repository row hides `...` at rest, reveals on hover with ZERO label width jitter,
    //    and pins the repository when activated.
    wait_for(cx, "central-facet-repo-gh-skills");
    assert!(cx
        .debug_bounds("central-facet-more-revealed-repo-gh-skills")
        .is_none());
    let repo_label_rest = bounds(cx, "central-facet-repo-gh-skills-label");
    hover_tag(cx, "central-facet-repo-gh-skills");
    wait_for(cx, "central-facet-more-revealed-repo-gh-skills");
    let repo_label_hover = bounds(cx, "central-facet-repo-gh-skills-label");
    assert_eq!(
        repo_label_rest, repo_label_hover,
        "hovering a row to reveal `...` must not jitter label geometry"
    );
    tap(cx, "central-facet-more-repo-gh-skills");
    press(cx, "enter");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.repositories
                .iter()
                .any(|r| r.repository.id == "gh-skills" && r.repository.pinned)
        })
    });

    // 3. Saved view row reveals `...` on hover AND on keyboard focus-within without pointer hover.
    let view_row_sel = leak_tag(format!("central-facet-{view_id}"));
    let view_label_sel = leak_tag(format!("central-facet-{view_id}-label"));
    let view_more_rev_sel = leak_tag(format!("central-facet-more-revealed-view-{view_id}"));
    cx.simulate_mouse_move(point(px(4.), px(4.)), None, Modifiers::default());
    redraw(cx);
    assert!(cx.debug_bounds(view_more_rev_sel).is_none());
    let view_label_rest = bounds(cx, view_label_sel);
    hover_tag(cx, view_row_sel);
    wait_for(cx, view_more_rev_sel);
    assert_eq!(bounds(cx, view_label_sel), view_label_rest);

    // Move pointer away and verify keyboard focus-within reveals `...` without jitter.
    cx.simulate_mouse_move(point(px(4.), px(4.)), None, Modifiers::default());
    redraw(cx);
    assert!(cx.debug_bounds(view_more_rev_sel).is_none());
    // Tab from the Save View button right above into the saved view row.
    tap(cx, "central-facet-section-saved"); // collapses saved section & focuses header
    tap(cx, "central-facet-section-saved"); // re-expands while focus stays on saved header
    cx.simulate_mouse_move(point(px(4.), px(4.)), None, Modifiers::default());
    redraw(cx);
    let mut revealed_by_keyboard = false;
    for _ in 0..4 {
        press(cx, "tab");
        if cx.debug_bounds(view_more_rev_sel).is_some() {
            revealed_by_keyboard = true;
            break;
        }
    }
    assert!(
        revealed_by_keyboard,
        "keyboard focus-within must reveal the saved-view overflow trigger"
    );
    assert_eq!(
        bounds(cx, view_label_sel),
        view_label_rest,
        "keyboard focus-within reveal must not jitter label geometry"
    );

    // 4. Create a tag group -> tag-group header menu exists AND tag row now reveals `...` to assign.
    tap(cx, "central-new-group");
    wait_for(cx, "central-name");
    cx.simulate_input("Engineering");
    press(cx, "enter");
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.groups.iter().any(|g| g.name == "Engineering"))
    });
    let group_id = cx.update(|_, cx| {
        h.central
            .read(cx)
            .library()
            .unwrap()
            .groups
            .iter()
            .find(|g| g.name == "Engineering")
            .unwrap()
            .id
            .clone()
    });
    let group_more_sel = leak_tag(format!("central-facet-tag-group-more-{group_id}"));
    wait_for(cx, group_more_sel);
    // Tag-group header management menu opens and triggers Rename cleanly.
    tap(cx, group_more_sel);
    press(cx, "enter");
    wait_for(cx, "central-name");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Tag row now has an assignable group -> `...` is hidden at rest, reveals on hover with zero jitter.
    wait_for(cx, tag_more_sel);
    cx.simulate_mouse_move(point(px(4.), px(4.)), None, Modifiers::default());
    redraw(cx);
    assert!(cx.debug_bounds(tag_more_rev_sel).is_none());
    let tag_label_rest = bounds(cx, tag_label_sel);
    hover_tag(cx, tag_row_sel);
    wait_for(cx, tag_more_rev_sel);
    assert_eq!(bounds(cx, tag_label_sel), tag_label_rest);

    // Open tag overflow menu and assign tag to `Engineering`.
    tap(cx, tag_more_sel);
    press(cx, "enter");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.tags
                .iter()
                .any(|t| t.id == tag_id && t.group_id.as_deref() == Some(group_id.as_str()))
        })
    });
}

/// The one expansion rule, end to end: the page's manual toggle first, then the
/// stored pin or a window of at least 1400 logical px. Pin and unpin both drop
/// the manual toggle.
#[gpui::test]
fn facet_expansion_follows_manual_toggle_then_pin_or_breakpoint(cx: &mut TestAppContext) {
    let (h, cx) = mount_shell_with(cx, ShellOptions::default());
    let resize = |cx: &mut VisualTestContext, width: f32| {
        cx.simulate_resize(size(px(width), px(800.)));
        redraw(cx);
        redraw(cx);
    };
    let open = |cx: &mut VisualTestContext| {
        redraw(cx);
        cx.debug_bounds("central-facets").is_some()
    };
    wait_for(cx, "skill-card-alpha-skill");

    // Narrow: closed by default. Manual open, pin, unpin.
    resize(cx, 1000.);
    assert!(!open(cx), "unpinned narrow window starts collapsed");
    tap(cx, "central-facets-toggle");
    assert!(open(cx), "manual toggle opens a narrow window");
    tap(cx, "central-pin-facets");
    settle(cx, |cx| h.settings.read(cx).central_sidebar_pinned());
    assert!(open(cx), "pinning keeps the panel open");
    tap(cx, "central-pin-facets");
    settle(cx, |cx| !h.settings.read(cx).central_sidebar_pinned());
    assert!(
        !open(cx),
        "unpinning dropped the manual toggle, so the narrow window collapses"
    );

    // The breakpoint is inclusive and only applies without a manual toggle.
    resize(cx, 1399.);
    assert!(!open(cx));
    resize(cx, 1400.);
    assert!(open(cx));
    tap(cx, "central-facets-toggle");
    assert!(!open(cx), "manual collapse beats the wide window");

    // The manual choice lasts for the session, across navigation.
    h.view
        .update(cx, |shell, cx| shell.navigate(Route::Dashboard, cx));
    redraw(cx);
    h.view
        .update(cx, |shell, cx| shell.navigate(Route::Central, cx));
    wait_for(cx, "skill-card-alpha-skill");
    assert!(!open(cx), "manual collapse survives leaving the page");

    // A manual collapse also beats the pin, until the pin itself is clicked.
    resize(cx, 1000.);
    tap(cx, "central-facets-toggle");
    tap(cx, "central-pin-facets");
    settle(cx, |cx| h.settings.read(cx).central_sidebar_pinned());
    tap(cx, "central-facets-toggle");
    assert!(!open(cx), "manual collapse beats the pin");
}

/// Two pages that adopt the shared panel: neither knows the other, both read
/// the one stored pin.
struct TwoPages {
    panels: [(&'static str, gpui::Entity<FacetPanelState>); 2],
}

impl TwoPages {
    fn new(cx: &mut gpui::Context<Self>) -> Self {
        use gpui::AppContext as _;
        let panels = ["left", "right"].map(|scope| (scope, cx.new(FacetPanelState::new)));
        for (_, panel) in &panels {
            cx.observe(panel, |_, _, cx| cx.notify()).detach();
        }
        Self { panels }
    }
}

impl gpui::Render for TwoPages {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _};
        let pages = self.panels.iter().map(|(scope, panel)| {
            let toggle = panel.clone();
            let mut row = gpui::div().flex().items_start().w_full().h(px(300.)).child(
                gpui::div()
                    .debug_selector(move || format!("{scope}-toggle"))
                    .child(
                        Button::new(*scope, "Toggle").on_click(move |_, window, cx| {
                            toggle.update(cx, |panel, cx| panel.toggle_open(window, cx))
                        }),
                    ),
            );
            if panel.read(cx).is_open(window, cx) {
                let mut rows = vec![FacetPanelState::section_header(
                    panel,
                    "group",
                    "Group".into(),
                    FacetSectionTier::Group,
                    format!("{scope}-group").into(),
                    cx,
                )
                .into_any_element()];
                if !panel.read(cx).is_collapsed("group") {
                    rows.push(
                        gpui::div()
                            .debug_selector(move || format!("{scope}-row"))
                            .child("Row")
                            .into_any_element(),
                    );
                }
                row = row.child(
                    FacetPanelState::panel(
                        panel,
                        scope,
                        &["group"],
                        ["Collapse".into(), "Expand".into()],
                        cx,
                    )
                    .section(rows),
                );
            }
            row
        });
        gpui::div().size_full().flex().flex_col().children(pages)
    }
}

#[gpui::test]
fn manual_expansion_and_groups_stay_per_page_while_the_pin_is_shared(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let store = std::sync::Arc::new(support::shell::MemoryStore::default());
    let settings = cx.update(|cx| {
        SettingsModel::install(
            SettingsDeps {
                store: store.clone(),
                system_language: skillport_desktop::i18n::Language::En,
                apply_language: std::rc::Rc::new(|_, _| {}),
                apply_fonts: std::rc::Rc::new(|_, _| {}),
            },
            cx,
        )
    });
    let (_, cx) = support::ui::mount(cx, |_, cx| TwoPages::new(cx));
    settle(cx, |cx| settings.read(cx).is_loaded());
    cx.simulate_resize(size(px(1000.), px(700.)));
    let shown = |cx: &mut VisualTestContext| {
        redraw(cx);
        ["left-facets", "right-facets"].map(|id| cx.debug_bounds(id).is_some())
    };
    assert_eq!(shown(cx), [false, false]);
    tap(cx, "left-toggle");
    assert_eq!(shown(cx), [true, false], "a manual toggle is per page");

    // Pinning one page opens the other through the stored preference only.
    tap(cx, "left-pin-facets");
    settle(cx, |cx| settings.read(cx).central_sidebar_pinned());
    assert_eq!(shown(cx), [true, true]);
    assert_eq!(
        store.take(),
        [("central_sidebar_pinned_v2".to_string(), "true".to_string())],
        "the pin reuses the existing key"
    );
    tap(cx, "right-toggle");
    assert_eq!(shown(cx), [true, false]);

    // Collapsing groups is per page too.
    tap(cx, "right-toggle");
    tap(cx, "left-group");
    redraw(cx);
    assert!(cx.debug_bounds("left-row").is_none());
    assert!(cx.debug_bounds("right-row").is_some());

    // Unpinning on the left clears only the left page's manual choice.
    tap(cx, "left-pin-facets");
    settle(cx, |cx| !settings.read(cx).central_sidebar_pinned());
    assert_eq!(shown(cx), [false, true]);
}
