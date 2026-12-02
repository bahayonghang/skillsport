import type {
  ActiveRefreshRepository,
  SkillUpdateApplyResult,
  SkillUpdateDecisions,
  SkillUpdateInventory,
  SkillUpdateInventoryProgressPayload,
  SkillUpdateInventoryRefreshProgress,
  UpdateCenterExecutionSummary,
  UpdateCenterFailureSummaryItem,
  UpdateCenterJobKind,
  UpdateCenterJobProgressPayload,
  UpdateCenterJobStatus,
} from "@/types/skillUpdateInventory";

export const UPDATE_INVENTORY_PROGRESS_EVENT =
  "central://skill-update-inventory-progress";
export const UPDATE_CENTER_JOB_PROGRESS_EVENT =
  "central://update-center-job-progress";

let refreshOperationSequence = 0;

export function createRefreshOperationId(): string {
  refreshOperationSequence += 1;
  return (
    globalThis.crypto?.randomUUID?.() ??
    `inventory-refresh-${Date.now()}-${refreshOperationSequence}`
  );
}

export function createJobId(): string {
  return (
    globalThis.crypto?.randomUUID?.() ??
    `job-${Date.now()}-${Math.random().toString(16).slice(2)}`
  );
}

function clampProgress(value: number, total: number): number {
  const normalized = Math.max(0, value);
  return total > 0 ? Math.min(normalized, total) : 0;
}

function addActiveRepository(
  repositories: ActiveRefreshRepository[],
  repository: ActiveRefreshRepository,
): ActiveRefreshRepository[] {
  const existingIndex = repositories.findIndex(
    (item) => item.key === repository.key,
  );
  if (existingIndex < 0) return [...repositories, repository];
  return repositories.map((item, index) =>
    index === existingIndex ? repository : item,
  );
}

function removeActiveRepository(
  repositories: ActiveRefreshRepository[],
  repositoryKey: string,
): ActiveRefreshRepository[] {
  return repositories.filter((item) => item.key !== repositoryKey);
}

export function mergeInventoryRefreshProgress(
  current: SkillUpdateInventoryRefreshProgress,
  payload: SkillUpdateInventoryProgressPayload,
): SkillUpdateInventoryRefreshProgress {
  const total = Math.max(0, payload.total);
  const completed = clampProgress(payload.completed, total);
  if (payload.status === "started") {
    return {
      ...current,
      phase: "checking",
      total,
      completed,
      activeRepositories: [],
    };
  }
  if (payload.status === "finalizing") {
    return {
      ...current,
      phase: "finalizing",
      total,
      completed,
      activeRepositories: [],
    };
  }

  const repositoryKey = payload.repositoryKey ?? "";
  const repositoryName = payload.repositoryName ?? "";
  if (!repositoryKey) {
    return { ...current, phase: "checking", total, completed };
  }
  if (payload.status === "repository_started" && repositoryName) {
    return {
      ...current,
      phase: "checking",
      total,
      completed,
      activeRepositories: addActiveRepository(current.activeRepositories, {
        key: repositoryKey,
        name: repositoryName,
      }),
    };
  }
  return {
    ...current,
    phase: "checking",
    total,
    completed,
    activeRepositories: removeActiveRepository(
      current.activeRepositories,
      repositoryKey,
    ),
  };
}

export function isTerminalJobStatus(status: UpdateCenterJobStatus): boolean {
  return (
    status === "completed" ||
    status === "partial" ||
    status === "cancelled" ||
    status === "failed"
  );
}

export function mergeUpdateCenterJobProgress(
  current: UpdateCenterJobProgressPayload,
  payload: UpdateCenterJobProgressPayload,
): UpdateCenterJobProgressPayload {
  if (payload.jobId !== current.jobId) return current;
  if (isTerminalJobStatus(current.status)) return current;

  const total = Math.max(0, payload.total);
  const rawCompleted = Math.max(
    current.completed,
    Math.max(0, payload.completed),
  );
  const completed = total > 0 ? Math.min(rawCompleted, total) : rawCompleted;
  const status: UpdateCenterJobStatus =
    current.status === "cancelling" &&
    (payload.status === "started" || payload.status === "running")
      ? "cancelling"
      : payload.status;

  return {
    ...current,
    kind: payload.kind ?? current.kind,
    status,
    phase: payload.phase,
    stepIndex: Math.max(0, payload.stepIndex),
    stepTotal: Math.max(payload.stepIndex, Math.max(0, payload.stepTotal)),
    completed,
    total,
    succeeded: Math.max(current.succeeded, Math.max(0, payload.succeeded)),
    failed: Math.max(current.failed, Math.max(0, payload.failed)),
    skipped: Math.max(current.skipped, Math.max(0, payload.skipped)),
    currentItem: payload.currentItem ?? null,
    batchIndex: payload.batchIndex ?? null,
    batchTotal: payload.batchTotal ?? null,
    subCompleted: payload.subCompleted ?? null,
    subTotal: payload.subTotal ?? null,
  };
}

export function isLeftoverOnlyDecisions(
  decisions: SkillUpdateDecisions,
): boolean {
  return (
    decisions.removeDeletedPlatformCopies.length > 0 &&
    decisions.keepMissing.length === 0 &&
    decisions.deleteMissing.length === 0 &&
    decisions.skipAdditions.length === 0 &&
    decisions.unskipAdditions.length === 0 &&
    decisions.importAdditions.length === 0 &&
    decisions.updates.length === 0 &&
    decisions.removePlatformDuplicates.length === 0
  );
}

export function countPlannedApplyItems(
  decisions: SkillUpdateDecisions,
): number {
  const imports = decisions.importAdditions.reduce(
    (sum, item) => sum + item.selections.length,
    0,
  );
  const duplicates = decisions.removePlatformDuplicates.reduce(
    (sum, item) => sum + Math.max(1, item.paths.length),
    0,
  );
  const leftovers = decisions.removeDeletedPlatformCopies.reduce(
    (sum, item) => sum + Math.max(1, item.paths.length),
    0,
  );
  return (
    decisions.keepMissing.length +
    decisions.deleteMissing.length +
    decisions.skipAdditions.length +
    decisions.unskipAdditions.length +
    imports +
    decisions.updates.length +
    duplicates +
    leftovers
  );
}

export function countPlannedApplySteps(
  decisions: SkillUpdateDecisions,
): number {
  let steps = 0;
  if (decisions.keepMissing.length > 0) steps += 1;
  if (decisions.deleteMissing.length > 0) steps += 1;
  if (decisions.skipAdditions.length > 0) steps += 1;
  if (decisions.unskipAdditions.length > 0) steps += 1;
  if (decisions.importAdditions.length > 0) steps += 1;
  if (decisions.updates.length > 0) steps += 1;
  if (decisions.removePlatformDuplicates.length > 0) steps += 1;
  if (decisions.removeDeletedPlatformCopies.length > 0) steps += 1;
  return steps > 0 ? steps + 1 : 0;
}

export function createInitialActiveJob(
  jobId: string,
  kind: UpdateCenterJobKind,
  stepTotal: number,
  total: number,
): UpdateCenterJobProgressPayload {
  return {
    jobId,
    kind,
    status: "started",
    phase: "preparing",
    stepIndex: 0,
    stepTotal,
    completed: 0,
    total,
    succeeded: 0,
    failed: 0,
    skipped: 0,
    currentItem: null,
    batchIndex: null,
    batchTotal: null,
    subCompleted: null,
    subTotal: null,
  };
}

export function buildExecutionSummary(
  kind: UpdateCenterJobKind,
  succeeded: number,
  skipped: number,
  cancelled: boolean,
  failures: UpdateCenterFailureSummaryItem[],
  error?: string | null,
): UpdateCenterExecutionSummary | null {
  if (!cancelled && failures.length === 0 && !error) {
    return null;
  }
  const status: UpdateCenterExecutionSummary["status"] = cancelled
    ? "cancelled"
    : succeeded > 0 || skipped > 0
      ? "partial"
      : "failed";
  return {
    kind,
    status,
    succeeded,
    failed: failures.length,
    skipped,
    cancelled,
    failures,
    error: error ?? null,
  };
}

export function emptyInventory(): SkillUpdateInventory {
  return {
    updatable: [],
    remoteAdded: [],
    remoteMissing: [],
    unsupported: [],
    platformDuplicates: [],
    deletedPlatformCopies: [],
    orphans: [],
    failedRepositories: [],
    generatedAt: new Date().toISOString(),
  };
}

export function emptyApplyResult(): SkillUpdateApplyResult {
  return {
    updatedSkillIds: [],
    keptMissingSkillIds: [],
    deletedSkillIds: [],
    importedSkillIds: [],
    skippedAdditions: [],
    unskippedAdditions: [],
    removedPlatformDuplicatePaths: [],
    removedDeletedPlatformCopyPaths: [],
    failures: [],
    cancelled: false,
  };
}
