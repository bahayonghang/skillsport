//! Dashboard projections from core read models.

use gpui::Pixels;
use skillport_core::services::dashboard::DashboardCentralSummary;
use skillport_core::services::skills_cli::SkillsCliSourceTypeBucket as Bucket;

use crate::theme::tokens::dashboard as geo;

/// Responsive column count for the 6-tile Dashboard Work Queues grid:
/// - `>= 960 px` content width -> 6 columns (single row)
/// - `720..960 px` -> 3 columns (two rows)
/// - `< 720 px` -> 2 columns (three rows)
pub fn queue_columns(content_width: Pixels) -> usize {
    if content_width >= geo::QUEUE_SIX_COL_MIN_W {
        6
    } else if content_width >= geo::QUEUE_THREE_COL_MIN_W {
        3
    } else {
        2
    }
}

/// Whether Dashboard two-column rows render side by side (`>= 824 px`).
pub fn is_wide_split(content_width: Pixels) -> bool {
    content_width >= geo::SPLIT_MIN_W
}

/// Whether the Readiness inset score tile sits beside its four factor rails.
pub fn is_readiness_inline(content_width: Pixels) -> bool {
    content_width >= geo::READINESS_INLINE_MIN_W
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queue {
    Updates,
    Review,
    Uncategorized,
    Unassigned,
}

impl Queue {
    /// Central's saved-view grammar distinguishes Smart tags from source filters.
    pub fn filter(self) -> &'static str {
        match self {
            Self::Updates => "tags=updates",
            Self::Review => "tags=ai-review",
            Self::Uncategorized => "tags=uncategorized",
            Self::Unassigned => "repos=unassigned",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    Review,
    Triage,
}

pub struct Overview {
    pub central: usize,
    pub sources: usize,
    pub queues: [(Queue, usize); 4],
    pub score: u32,
    pub factors: [u32; 4],
}

impl From<&DashboardCentralSummary> for Overview {
    fn from(summary: &DashboardCentralSummary) -> Self {
        let r = summary.readiness;
        Self {
            central: summary.central_skill_count,
            sources: summary.source_repositories.len(),
            queues: [
                (Queue::Updates, summary.updates_available),
                (Queue::Review, summary.ai_review_count),
                (Queue::Uncategorized, summary.uncategorized_count),
                (Queue::Unassigned, summary.unassigned_source_count),
            ],
            score: r.score.min(100),
            factors: [
                r.categorized_ratio,
                r.described_ratio,
                r.sourced_ratio,
                r.install_health_ratio,
            ]
            .map(|ratio| (ratio.clamp(0., 1.) * 100.).round() as u32),
        }
    }
}

impl Overview {
    pub fn status(&self) -> Health {
        match self.score {
            80.. => Health::Ready,
            50.. => Health::Review,
            _ => Health::Triage,
        }
    }
}

/// Independent Local-only inventory. Keep all platforms, including zeros, in
/// the install-target order. The UI never retains paths or the global lock.
pub struct Census {
    pub installed: usize,
    pub linked: usize,
    pub sources: Vec<(Bucket, usize)>,
    pub platforms: Vec<(String, usize)>,
}

impl Census {
    pub fn new<'a>(
        skills: impl IntoIterator<Item = (Bucket, &'a [String])>,
        targets: impl IntoIterator<Item = String>,
    ) -> Self {
        use Bucket::*;
        let mut sources = [
            Github,
            Gitlab,
            Git,
            Mintlify,
            Huggingface,
            Local,
            WellKnown,
            Unknown,
        ]
        .map(|kind| (kind, 0));
        let mut platforms = targets
            .into_iter()
            .map(|name| (name, 0))
            .collect::<Vec<_>>();
        let (mut installed, mut linked) = (0, 0);
        for (bucket, agents) in skills {
            installed += 1;
            linked += usize::from(!agents.is_empty());
            if let Some((_, count)) = sources.iter_mut().find(|(kind, _)| *kind == bucket) {
                *count += 1;
            }
            for (name, count) in &mut platforms {
                *count += usize::from(agents.contains(name));
            }
        }
        Self {
            installed,
            linked,
            platforms,
            sources: sources.into_iter().filter(|(_, n)| *n > 0).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skillport_core::services::dashboard::{DashboardCentralSummary, DashboardReadiness};

    #[test]
    fn local_census_keeps_zero_counts_and_order_and_counts_agents_once_per_skill() {
        let names = [
            "Cursor".to_string(),
            "A very long platform name".to_string(),
            "Codex".to_string(),
        ];
        let agents = [
            "Codex".to_string(),
            "Codex".to_string(),
            "Cursor".to_string(),
        ];
        let census = Census::new(
            [
                (Bucket::Local, agents.as_slice()),
                (Bucket::Github, &[]),
                (Bucket::Github, &agents[..1]),
            ],
            names.clone(),
        );
        assert_eq!((census.installed, census.linked), (3, 2));
        assert_eq!(census.sources, [(Bucket::Github, 2), (Bucket::Local, 1)]);
        assert_eq!(
            census.platforms,
            names.into_iter().zip([1, 0, 2]).collect::<Vec<_>>()
        );
        let empty = Census::new([], []);
        assert_eq!(
            (empty.installed, empty.linked, empty.sources.len()),
            (0, 0, 0)
        );
    }

    #[test]
    fn dashboard_uses_summary_counts_and_opens_each_queue_in_its_own_central_filter() {
        let summary = DashboardCentralSummary {
            central_skill_count: 12,
            updates_available: 3,
            ai_review_count: 2,
            uncategorized_count: 1,
            unassigned_source_count: 0,
            readiness: DashboardReadiness {
                score: 65,
                categorized_ratio: 0.916,
                ..Default::default()
            },
            source_repositories: vec![],
        };
        let view = Overview::from(&summary);
        assert_eq!((view.central, view.sources), (12, 0));
        assert_eq!(
            view.queues.map(|(queue, n)| (queue.filter(), n)),
            [
                ("tags=updates", 3),
                ("tags=ai-review", 2),
                ("tags=uncategorized", 1),
                ("repos=unassigned", 0),
            ]
        );
        assert_eq!(view.status(), Health::Review);
        assert_eq!(view.factors, [92, 0, 0, 0]);
    }

    #[test]
    fn responsive_dashboard_breakpoints_follow_6_3_2_and_split_thresholds() {
        use gpui::px;
        assert_eq!(queue_columns(px(1200.0)), 6);
        assert_eq!(queue_columns(px(968.0)), 6);
        assert_eq!(queue_columns(px(960.0)), 6);
        assert_eq!(queue_columns(px(959.9)), 3);
        assert_eq!(queue_columns(px(792.0)), 3);
        assert_eq!(queue_columns(px(720.0)), 3);
        assert_eq!(queue_columns(px(719.9)), 2);
        assert_eq!(queue_columns(px(708.0)), 2);

        assert!(is_wide_split(px(824.0)));
        assert!(!is_wide_split(px(823.9)));
        assert!(is_readiness_inline(px(480.0)));
        assert!(!is_readiness_inline(px(479.9)));
    }
}
