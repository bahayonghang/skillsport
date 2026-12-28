use super::{
    ForceRepositoryMirrorResult, ForceSkillUpdateResult, SkillUpdateApplyFailure,
    SkillUpdateApplyResult, UpdateCenterJobStatus,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommitState {
    NotCommitted,
    Unknown,
    Committed,
}
impl CommitState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotCommitted => "not_committed",
            Self::Unknown => "unknown",
            Self::Committed => "committed",
        }
    }
}

/// 老报告没有未执行数或批级诊断，不能根据当前清单反推。
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WriteRemainder {
    pub skipped_count: usize,
    pub unstarted: usize,
    pub batch_failures: Vec<SkillUpdateApplyFailure>,
}

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub struct WriteSummary {
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub unstarted: usize,
    pub cancelled: bool,
    pub batch_failed: bool,
}

impl WriteSummary {
    pub fn status(self) -> UpdateCenterJobStatus {
        if self.cancelled {
            UpdateCenterJobStatus::Cancelled
        } else if self.failed == 0 && !self.batch_failed {
            UpdateCenterJobStatus::Completed
        } else if self.succeeded == 0 && self.skipped == 0 {
            UpdateCenterJobStatus::Failed
        } else {
            UpdateCenterJobStatus::Partial
        }
    }
    pub fn completed(self) -> usize {
        self.succeeded + self.failed + self.skipped
    }
}

impl WriteRemainder {
    fn summary(
        &self,
        succeeded: usize,
        failed: usize,
        skipped: usize,
        cancelled: bool,
    ) -> WriteSummary {
        WriteSummary {
            succeeded,
            failed,
            skipped: skipped + self.skipped_count,
            unstarted: self.unstarted,
            cancelled,
            batch_failed: !self.batch_failures.is_empty(),
        }
    }
}

impl SkillUpdateApplyResult {
    pub fn summary(&self) -> WriteSummary {
        self.remainder.summary(
            self.updated_skill_ids.len()
                + self.kept_missing_skill_ids.len()
                + self.deleted_skill_ids.len()
                + self.imported_skill_ids.len()
                + self.unskipped_additions.len()
                + self.removed_platform_duplicate_paths.len()
                + self.removed_deleted_platform_copy_paths.len(),
            self.failures.len(),
            self.skipped_additions.len(),
            self.cancelled,
        )
    }
}
impl ForceSkillUpdateResult {
    pub fn summary(&self) -> WriteSummary {
        self.remainder.summary(
            self.overwritten.len() + self.completed.len(),
            self.failed.len(),
            self.skipped.len(),
            self.cancelled,
        )
    }
}
impl ForceRepositoryMirrorResult {
    pub fn summary(&self) -> WriteSummary {
        self.remainder.summary(
            self.overwritten.len() + self.imported.len() + self.deleted.succeeded.len(),
            self.failed_items.len() + self.failed_repositories.len() + self.deleted.failed.len(),
            self.skipped.len(),
            self.cancelled,
        )
    }
}
