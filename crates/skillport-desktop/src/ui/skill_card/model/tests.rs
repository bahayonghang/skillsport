//! Cases migrated from 1.x `UnifiedSkillCard.test.tsx`,
//! `unifiedSkillCardVariants.test.tsx`, `centralSkillCardProps.test.ts` and
//! the `SkillCardDenseRow` rules, against the pure model.

use super::*;
use crate::ui::skill_card::scenario::*;

const EN: Language = Language::En;

fn core() -> CardCore {
    CardCore::new("pdf", "pdf-tools").description("Read and fill PDF forms")
}

fn platform(id: &str) -> PlatformRef {
    PlatformRef::new(id, id.to_uppercase())
}

fn project(id: &str, path: &str) -> LinkedProject {
    LinkedProject {
        project_id: id.into(),
        path: path.into(),
    }
}

fn labels(chips: &[Chip]) -> Vec<&str> {
    chips.iter().map(|chip| chip.label.as_ref()).collect()
}

fn actions<A: Copy>(model: &CardModel<A>) -> Vec<A> {
    model.actions.iter().map(|a| a.action).collect()
}

#[test]
fn ai_summary_wins_over_the_description_and_blank_is_ignored() {
    let card = core().ai_summary("Summarised by AI");
    let ai = summary(&card).unwrap();
    assert_eq!(ai.text.as_ref(), "Summarised by AI");
    assert!(ai.ai);

    let blank = core().ai_summary("   ");
    let plain = summary(&blank).unwrap();
    assert_eq!(plain.text.as_ref(), "Read and fill PDF forms");
    assert!(!plain.ai);

    assert_eq!(super::summary(&CardCore::new("k", "n")), None);
    assert_eq!(
        super::summary(&CardCore::new("k", "n").description(" ")),
        None
    );
}

#[test]
fn tags_show_two_then_overflow() {
    let tags: Vec<SharedString> = ["a", "b", "c", "d"].map(SharedString::from).into();
    let (shown, more) = visible(&tags, MAX_TAGS);
    assert_eq!(shown, &tags[..2]);
    assert_eq!(more, 2);
    let (shown, more) = visible(&tags[..1], MAX_TAGS);
    assert_eq!((shown.len(), more), (1, 0));
}

#[test]
fn install_dots_switch_to_a_count_above_six() {
    assert_eq!(install_dots(0), Dots::None);
    assert_eq!(install_dots(6), Dots::Dots(6));
    assert_eq!(install_dots(7), Dots::Count(7));
}

#[test]
fn update_is_enabled_only_for_explicit_update_available() {
    let mut card = CentralCard::new(core());
    let update = |card: &CentralCard| {
        card.model(EN)
            .actions
            .into_iter()
            .find(|a| a.action == CentralAction::Update)
            .unwrap()
    };
    assert!(!update(&card).enabled, "no check yet");
    assert_eq!(
        update(&card).tooltip.as_deref(),
        Some("Check updates first")
    );

    for status in [
        UpdateStatus::NotChecked,
        UpdateStatus::UpToDate,
        UpdateStatus::Unsupported,
        UpdateStatus::RemoteMissing,
        UpdateStatus::Error,
    ] {
        card.update = Some(UpdateState::new(status));
        assert!(!update(&card).enabled, "{status:?}");
    }

    card.update = Some(UpdateState::new(UpdateStatus::UpdateAvailable));
    assert!(update(&card).enabled);
    assert_eq!(update(&card).tooltip, None);

    card.update.as_mut().unwrap().updating = true;
    let running = update(&card);
    assert!(!running.enabled && running.busy);

    let mut failed = UpdateState::new(UpdateStatus::Error);
    failed.error = Some("Network unreachable".into());
    card.update = Some(failed);
    assert_eq!(
        update(&card).tooltip.as_deref(),
        Some("Network unreachable")
    );
}

#[test]
fn update_status_chip_tones() {
    let chip = |status| update_chip(&UpdateState::new(status), EN);
    assert_eq!(chip(UpdateStatus::UpToDate), None, "up to date is quiet");
    assert_eq!(chip(UpdateStatus::NotChecked), None);
    let available = chip(UpdateStatus::UpdateAvailable).unwrap();
    assert_eq!(available.tone, Tone::Warning);
    assert_eq!(available.label.as_ref(), "Update available");
    assert_eq!(
        chip(UpdateStatus::RemoteMissing).unwrap().tone,
        Tone::Warning
    );
    assert_eq!(chip(UpdateStatus::Error).unwrap().tone, Tone::Danger);
}

#[test]
fn usage_badge_shows_only_above_zero() {
    assert_eq!(usage_chip(None, EN), None);
    assert_eq!(usage_chip(Some(0), EN), None);
    let chip = usage_chip(Some(12), EN).unwrap();
    assert_eq!(chip.label.as_ref(), "12× · 30d");
    assert_eq!(
        chip.tooltip.as_deref(),
        Some("12 calls in the last 30 days")
    );
}

#[test]
fn linked_projects_dedupe_by_id_and_show_basenames() {
    let projects = [
        project("p1", "D:/work/alpha"),
        project("p1", "D:/work/alpha"),
        project("p2", "E:\\other\\alpha\\"),
        project("p3", "/"),
    ];
    let chips = project_chips(&projects, EN);
    assert_eq!(
        labels(&chips),
        ["alpha", "alpha", "Project"],
        "deduped by id; equal basenames stay distinct; empty falls back"
    );
    assert_eq!(chips[1].tooltip.as_deref(), Some("E:\\other\\alpha\\"));
    assert!(project_chips(&[], EN).is_empty());
}

#[test]
fn lifetime_rank_or_no_record() {
    let rank = |rank, count| rank_stat(LifetimeUsage { rank, count }, EN);
    assert_eq!(rank(Some(3), 41).label.as_ref(), "#3 · 41");
    assert!(rank(Some(3), 41).recorded);
    assert_eq!(rank(None, 0).label.as_ref(), "No record");
    assert_eq!(rank(Some(0), 5).label.as_ref(), "No record");
    assert!(!rank(None, 0).recorded);

    let mut card = PlatformCard::new(core(), platform("claude"));
    assert_eq!(card.model(EN).rank, None, "hidden until loaded");
    assert_eq!(card.model(EN).recent, None, "hidden until loaded");
    card.lifetime = Some(LifetimeUsage {
        rank: Some(1),
        count: 9,
    });
    assert_eq!(card.model(EN).rank.unwrap().label.as_ref(), "#1 · 9");
}

#[test]
fn recent_calls_name_their_period_and_never_show_a_zero() {
    let calls = |count| recent_stat(count, EN);
    assert_eq!(calls(12).label.as_ref(), "12× · 30d");
    assert_eq!(calls(12).tooltip.as_ref(), "12 calls in the last 30 days");
    assert!(calls(12).recorded);
    assert_eq!(calls(0).label.as_ref(), "— · 30d");
    assert_eq!(calls(0).tooltip.as_ref(), "No calls in the last 30 days");
    assert!(!calls(0).recorded);
}

#[test]
fn reserved_action_slots_match_the_drawn_actions() {
    fn check<S: Scenario>(card: S) {
        assert_eq!(card.action_slots(), card.model(EN).actions.len());
    }
    check(CentralCard::new(core()));
    check(PlatformCard::new(core(), platform("claude")));
    let mut locked = PlatformCard::new(core(), platform("claude"));
    locked.read_only = true;
    check(locked);
    check(ProjectCard::new(core(), ProjectOrigin::Central));
    check(ProjectCard::new(core(), ProjectOrigin::Project));
    check(ProjectCard::new(core(), ProjectOrigin::Available));
    for installable in [true, false] {
        let mut market = MarketplaceCard::new(core());
        market.installable = installable;
        check(market);
    }
    check(SkillsCliCard::new(core()));
    check(CollectionCard::new(core()));
    for central in [true, false] {
        check(VaultCard {
            core: core(),
            vault: "notes".into(),
            central,
        });
    }
}

#[test]
fn platform_origin_prefers_the_backend_then_the_link_type() {
    use InstallOrigin::*;
    assert_eq!(
        platform_origin(Some(SkillsCli), LinkType::Symlink),
        SkillsCli
    );
    assert_eq!(platform_origin(None, LinkType::Symlink), Central);
    assert_eq!(platform_origin(None, LinkType::Copy), Standalone);
    assert_eq!(platform_origin(None, LinkType::Native), Standalone);
}

#[test]
fn symlink_platform_row_maps_to_the_central_chip() {
    let mut card = PlatformCard::new(core(), platform("claude"));
    card.link_type = LinkType::Symlink;
    let source = card.model(EN).source.unwrap();
    assert_eq!(source.label.as_ref(), "Central Skills");
    assert_eq!(source.tone, Tone::Info);
    assert_eq!(source.tooltip.as_deref(), Some("Central Skills · symlink"));
}

#[test]
fn plugin_merges_into_one_chip_and_skips_read_only() {
    let mut card = PlatformCard::new(core(), platform("claude"));
    card.source_kind = SourceKind::Plugin;
    card.read_only = true;
    let model = card.model(EN);
    assert_eq!(
        model.source.as_ref().unwrap().label.as_ref(),
        "Plugin source"
    );
    assert_eq!(model.read_only, None, "the plugin source says it");
    assert!(!model.selectable);
    assert!(actions(&model).is_empty());
    assert_eq!(model.detail, Some(PlatformAction::Detail));

    card.source_kind = SourceKind::User;
    let model = card.model(EN);
    assert!(actions(&model).is_empty());
    assert_eq!(model.source.unwrap().label.as_ref(), "Standalone");
    assert_eq!(model.read_only.unwrap().label.as_ref(), "Read-only");
}

#[test]
fn a_platform_repository_is_the_source_with_the_central_page_color() {
    let mut card = PlatformCard::new(core(), platform("claude"));
    card.repository = Some("anthropics/skills".into());
    let mut central = CentralCard::new(core());
    central.repository = card.repository.clone();
    let model = card.model(EN);
    let source = model.source.unwrap();
    assert_eq!(source.label.as_ref(), "anthropics/skills");
    assert_eq!(
        source.tooltip.as_deref(),
        Some("anthropics/skills · Standalone · copy"),
        "the tooltip still says how the copy got here"
    );
    assert!(model.source_dot.is_some());
    assert_eq!(model.source_dot, central.model(EN).source_dot);
    assert_eq!(model.read_only, None);

    card.source_kind = SourceKind::Plugin;
    let model = card.model(EN);
    assert_eq!(
        model.read_only.unwrap().label.as_ref(),
        "Read-only",
        "the repository replaced the plugin source that said so"
    );
    card.repository = None;
    let source = card.model(EN).source.unwrap();
    assert_eq!(source.tooltip.as_deref(), Some("Plugin source · Read-only"));
}

#[test]
fn platform_uninstall_names_skill_and_platform() {
    let model = PlatformCard::new(core(), platform("cursor")).model(EN);
    assert!(model.selectable);
    let uninstall = &model.actions[1];
    assert_eq!(uninstall.action, PlatformAction::Uninstall);
    assert!(uninstall.danger);
    assert_eq!(uninstall.label.as_ref(), "Uninstall pdf-tools from CURSOR");
}

#[test]
fn central_card_maps_every_field() {
    let mut card = CentralCard::new(core());
    card.tags = vec!["pdf".into(), "forms".into(), "office".into()];
    card.installed = vec![platform("claude"), platform("codex")];
    card.repository = Some("anthropics/skills".into());
    card.usage_30d = Some(4);
    card.linked_projects = vec![project("p", "D:/repo/site")];
    let model = card.model(EN);
    assert_eq!(model.key.as_ref(), "pdf");
    assert!(model.selectable);
    assert_eq!(model.detail, Some(CentralAction::Detail));
    assert_eq!(model.tags.len(), 3);
    assert_eq!(model.dots(), Dots::Dots(2));
    let source = model.source.as_ref().unwrap();
    assert!(source.mono);
    assert_eq!(source.label.as_ref(), "anthropics/skills");

    let mut unknown = CentralCard::new(core());
    unknown.repository = Some("Unassigned source".into());
    unknown.repository_color = Some(UNKNOWN_REPO_COLOR);
    let unknown_source = unknown.model(EN).source.unwrap();
    assert!(
        !unknown_source.mono,
        "human fallback source label must use UI sans, not monospace (Gate 64)"
    );
    assert_eq!(labels(&model.chips), ["4× · 30d", "site"]);
    assert_eq!(
        actions(&model),
        [
            CentralAction::InstallTo,
            CentralAction::Update,
            CentralAction::UninstallFromPlatforms,
            CentralAction::Tags,
            CentralAction::Delete,
        ],
        "primary first"
    );
    assert_eq!(
        model.actions[0].label.as_ref(),
        "Install pdf-tools to platforms"
    );
    assert!(model.actions[4].danger);
}

#[test]
fn project_marketplace_and_collection_offer_only_their_actions() {
    let mut project = ProjectCard::new(core(), ProjectOrigin::Project);
    project.installed = vec![platform("claude")];
    project.switches = vec![PlatformToggle::new(
        platform("claude"),
        PlatformIconState::Installed,
    )]
    .into();
    let model = project.model(EN);
    assert_eq!(actions(&model), [ProjectAction::Remove]);
    assert_eq!(model.detail, Some(ProjectAction::Detail));
    assert!(!model.selectable);
    assert_eq!(model.platforms, [platform("claude")]);
    assert!(
        model.platform_toggles.is_empty(),
        "it is installed nowhere else"
    );
    project.origin = ProjectOrigin::Central;
    let model = project.model(EN);
    assert_eq!(
        actions(&model),
        [ProjectAction::Locations, ProjectAction::Remove]
    );
    assert_eq!(model.detail, Some(ProjectAction::Detail));
    assert_eq!(model.platform_toggles.len(), 1);
    assert!(model.all_platforms.is_some(), "+N opens the locations");
    assert!(model.actions[1].enabled);
    project.lock = Some("wait".into());
    let model = project.model(EN);
    assert!(model.actions[0].enabled && !model.actions[1].enabled);
    assert_eq!(model.actions[1].tooltip.as_deref(), Some("wait"));
    project.origin = ProjectOrigin::Available;
    let model = project.model(EN);
    assert_eq!(actions(&model), [ProjectAction::Locations]);
    assert_eq!(model.platform_toggles.len(), 1, "one click installs it");

    let mut market = MarketplaceCard::new(core());
    market.publisher = Some("acme".into());
    let model = market.model(EN);
    assert_eq!(actions(&model), [MarketplaceAction::Install]);
    assert_eq!(model.actions[0].label.as_ref(), "Install pdf-tools");
    assert!(!model.selectable);
    assert!(model.platforms.is_empty());
    market.installable = false;
    assert!(market.model(EN).actions.is_empty(), "recommended tab");

    let model = CollectionCard::new(core()).model(EN);
    assert_eq!(
        actions(&model),
        [CollectionAction::InstallTo, CollectionAction::Remove]
    );
    assert_eq!(
        model.actions[1].label.as_ref(),
        "Remove pdf-tools from collection"
    );
}

fn placement(id: &str, state: PlacementState) -> Placement {
    Placement {
        platform: platform(id),
        state,
    }
}

#[test]
fn skills_cli_status_only_without_a_managed_link() {
    use PlacementState::*;
    assert_eq!(
        placement_status(&[placement("a", ManagedLink), placement("b", Conflict)]),
        None
    );
    assert_eq!(placement_status(&[]), Some(Missing));
    assert_eq!(
        placement_status(&[placement("a", Unavailable), placement("b", Unavailable)]),
        Some(Unavailable)
    );
    assert_eq!(
        placement_status(&[placement("a", DirectCopy), placement("b", Conflict)]),
        Some(Conflict),
        "conflict wins"
    );
    assert_eq!(
        placement_status(&[placement("a", Unavailable), placement("b", Missing)]),
        Some(Missing)
    );
    assert_eq!(
        placement_status(&[placement("a", Missing), placement("b", DirectCopy)]),
        Some(DirectCopy)
    );
}

#[test]
fn skills_cli_card_shows_path_links_and_lock() {
    use PlacementState::*;
    let mut card = SkillsCliCard::new(core());
    card.placements = (0..6)
        .map(|i| placement(&format!("p{i}"), ManagedLink))
        .collect();
    card.placements.push(placement("x", Conflict));
    let model = card.model(EN);
    let summary = model.summary.clone().unwrap();
    assert!(summary.mono);
    assert_eq!(summary.text.as_ref(), "Path unavailable");
    assert_eq!(model.platforms.len(), 6, "managed links only");
    assert_eq!(model.status, None);
    assert_eq!(
        actions(&model),
        [SkillsCliAction::ManageLinks, SkillsCliAction::Uninstall]
    );

    card.path = Some(" ~/.agents/skills/pdf ".into());
    card.placements = vec![placement("x", DirectCopy)];
    card.update_available = true;
    card.uninstall_lock = Some("A batch is running".into());
    let model = card.model(EN);
    assert_eq!(model.summary.unwrap().text.as_ref(), "~/.agents/skills/pdf");
    assert_eq!(model.status.unwrap().label.as_ref(), "Update");
    assert_eq!(labels(&model.chips), ["Direct copy"]);
    let uninstall = &model.actions[1];
    assert!(!uninstall.enabled);
    assert_eq!(uninstall.tooltip.as_deref(), Some("A batch is running"));
}

#[test]
fn busy_disables_every_action() {
    let mut model = CentralCard::new(core()).model(EN);
    model.set_busy();
    assert!(model.actions.iter().all(|a| !a.enabled));
}

#[test]
fn chinese_labels_come_from_the_catalog() {
    let model = CollectionCard::new(core()).model(Language::Zh);
    assert_ne!(
        model.actions[1].label.as_ref(),
        "Remove pdf-tools from collection"
    );
    assert!(model.actions[1].label.contains("pdf-tools"));
}

#[test]
fn cli_source_identifies_the_repository_when_the_relative_path_repeats_the_name() {
    let mut card = SkillsCliCard::new(
        CardCore::new("docs-lint", "docs-lint").description("studio/docs-tools"),
    );
    card.path = Some("docs-lint".into());
    let summary = card.model(EN).summary.unwrap();
    assert_eq!(summary.text.as_ref(), "studio/docs-tools");
    assert!(!summary.mono);
}

#[test]
fn central_card_projects_platform_toggles_add_tag_and_copy_action() {
    use crate::ui::PlatformIconState;

    fn assert_copy<T: Copy>() {}
    assert_copy::<CentralAction>();

    let mut card = CentralCard::new(core());
    card.repository = Some("anthropics/skills".into());
    card.platform_toggles = vec![
        PlatformToggle::new(platform("claude-code"), PlatformIconState::Installed),
        PlatformToggle::new(platform("codex"), PlatformIconState::Uninstalled),
        PlatformToggle::new(platform("cursor"), PlatformIconState::Locked),
    ];
    let model = card.model(EN);
    assert_eq!(model.add_tag, Some(CentralAction::Tags));
    assert!(model.source_dot.is_some());
    assert_eq!(model.platform_toggles.len(), 3);
    assert_eq!(
        model.platform_toggles[0].state,
        PlatformIconState::Installed
    );
    assert_eq!(model.platform_toggles[2].state, PlatformIconState::Locked);
}
