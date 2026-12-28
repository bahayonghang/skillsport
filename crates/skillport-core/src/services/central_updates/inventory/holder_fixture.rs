//! 挂载测试用真实交换与真实恢复记录。缓存只包含隔离仓库的一份本地快照。
use super::*;
use crate::services::central_updates::snapshots::CentralUpdateRepositorySnapshot;
use crate::services::github_import::{repository_snapshot_digest_from_local, GitHubRepoSnapshot};

pub async fn held_update(pool: &DbPool, epoch: u64) -> ForceSkillUpdateResult {
    let cache = CentralUpdateSnapshotCache::default();
    let snapshot = GitHubRepoSnapshot {
        files: HashMap::from([(
            "skills/gamma/SKILL.md".into(),
            b"---\nname: Gamma\n---\nupdated".to_vec(),
        )]),
    };
    let digest = repository_snapshot_digest_from_local(&snapshot);
    cache
        .insert(
            "acme-org/skills-pack/main".into(),
            CentralUpdateRepositorySnapshot::new("a".repeat(40), digest, snapshot),
        )
        .unwrap();
    WriteReference::for_target_epoch(
        epoch,
        force_update_central_skills_with_progress(
            pool,
            &CentralFs::Local,
            "held-update",
            &std::sync::atomic::AtomicBool::new(false),
            None,
            &reqwest::Client::builder().no_proxy().build().unwrap(),
            &cache,
            SnapshotCachePolicy::UseFresh,
            ForceSkillUpdateRequest {
                skill_ids: vec!["gamma".into()],
                refresh_copy_installations: false,
            },
            None,
        ),
    )
    .await
    .unwrap()
}
