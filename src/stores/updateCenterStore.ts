import { create } from "zustand";

import { invoke, isTauriRuntime, listen } from "@/lib/ipc";
import { backendErrorStateValue } from "@/lib/backendError";
import type {
  ForceRepositoryMirrorRequest,
  ForceRepositoryMirrorResult,
  ForceSkillUpdateRequest,
  ForceSkillUpdateResult,
  SkillRefreshContext,
  SkillRefreshMode,
  SkillRefreshScope,
  SkillUpdateApplyResult,
  SkillUpdateDecisions,
  SkillUpdateInventory,
  SkillUpdateInventoryProgressPayload,
  SkillUpdateInventoryRefreshProgress,
  UpdateCenterExecutionSummary,
  UpdateCenterFailureSummaryItem,
  UpdateCenterJobKind,
  UpdateCenterJobProgressPayload,
} from "@/types/skillUpdateInventory";
import { normalizeRefreshContext } from "@/lib/updateCenterRefreshScope";
import { normalizeUpdateCheckMode } from "@/lib/updateCheckMode";
import {
  buildExecutionSummary,
  countPlannedApplyItems,
  countPlannedApplySteps,
  createInitialActiveJob,
  createJobId,
  createRefreshOperationId,
  emptyApplyResult,
  emptyInventory,
  isLeftoverOnlyDecisions,
  isTerminalJobStatus,
  mergeInventoryRefreshProgress,
  mergeUpdateCenterJobProgress,
  UPDATE_CENTER_JOB_PROGRESS_EVENT,
  UPDATE_INVENTORY_PROGRESS_EVENT,
} from "@/stores/updateCenterProgress";

export {
  mergeInventoryRefreshProgress,
  mergeUpdateCenterJobProgress,
  UPDATE_CENTER_JOB_PROGRESS_EVENT,
};

export interface SkillInventoryFlags {
  /** inventory.updatable 中含此 skill_id（远端有新版本可拉取）。 */
  hasUpdate: boolean;
  /** inventory.remoteMissing 中含此 skill_id（远端已删除该 skill）。 */
  isMissing: boolean;
  /** inventory.remoteAdded 中含此 skillId（远端新增 candidate，未导入中央库）。 */
  isAdded: boolean;
  /** inventory.platformDuplicates 中含此 skill_id（平台目录存在多份冗余副本）。 */
  hasDuplicate: boolean;
  /** inventory.orphans 中含此 skillId（symlink 失效或孤儿副本）。 */
  isOrphan: boolean;
}

const EMPTY_FLAGS: SkillInventoryFlags = {
  hasUpdate: false,
  isMissing: false,
  isAdded: false,
  hasDuplicate: false,
  isOrphan: false,
};

export type UpdateCenterTab =
  | "updatable"
  | "added"
  | "missing"
  | "failed"
  | "unsupported"
  | "duplicates"
  | "deletedPlatformCopies"
  | "orphans";

export interface RetryRepositoriesResult {
  succeeded: string[];
  failed: string[];
}

interface UpdateCenterState {
  inventory: SkillUpdateInventory | null;
  isRefreshing: boolean;
  /** Repository ids with a retry in flight, so their row can show progress. */
  retryingRepositoryIds: string[];
  refreshProgress: SkillUpdateInventoryRefreshProgress | null;
  isApplying: boolean;
  isForcing: boolean;
  activeJob: UpdateCenterJobProgressPayload | null;
  lastResult: UpdateCenterExecutionSummary | null;
  lastRefreshedAt: string | null;
  isDialogOpen: boolean;
  activeTab: UpdateCenterTab;
  refreshContext: SkillRefreshContext;
  refreshMode: SkillRefreshMode;
  error: string | null;
  /**
   * Apply (or force) committed but inventory reload failed. The last write is
   * real; the panel snapshot may be stale until the next successful load.
   */
  requiresInventoryReload: boolean;
  refresh(scope: SkillRefreshScope): Promise<SkillUpdateInventory | null>;
  retryRepositories(
    repositoryIds: string[],
    scope: SkillRefreshScope,
    options?: { mode?: SkillRefreshMode },
  ): Promise<RetryRepositoriesResult>;
  apply(
    decisions: SkillUpdateDecisions,
    scope?: SkillRefreshScope,
  ): Promise<SkillUpdateApplyResult>;
  clear(scope?: SkillRefreshScope): Promise<void>;
  loadInventory(scope?: SkillRefreshScope): Promise<void>;
  scanDuplicates(agentIds?: string[]): Promise<void>;
  scanDeletedPlatformCopies(agentIds?: string[]): Promise<void>;
  forceUpdateSkills(
    request: ForceSkillUpdateRequest,
    scope?: SkillRefreshScope,
  ): Promise<ForceSkillUpdateResult>;
  forceMirrorRepositories(
    request: ForceRepositoryMirrorRequest,
    scope?: SkillRefreshScope,
  ): Promise<ForceRepositoryMirrorResult>;
  cancelActiveJob(): Promise<void>;
  dismissLastResult(): void;
  openDialog(
    tab?: UpdateCenterTab,
    context?: Partial<SkillRefreshContext> & { mode?: SkillRefreshMode },
  ): void;
  closeDialog(): void;
  setActiveTab(tab: UpdateCenterTab): void;
  setRefreshMode(mode: SkillRefreshMode): void;
}

export const useUpdateCenterStore = create<UpdateCenterState>((set, get) => {
  async function runTrackedWriteJob<TResult>(options: {
    flag: "isApplying" | "isForcing";
    kind: UpdateCenterJobKind;
    stepTotal: number;
    total: number;
    scope?: SkillRefreshScope;
    execute: (jobId: string) => Promise<TResult>;
    fallbackResult: () => TResult;
    summarize: (result: TResult) => UpdateCenterExecutionSummary | null;
  }): Promise<TResult> {
    if (get().isApplying || get().isForcing) {
      throw new Error(
        "job.central_update_busy:A Central update job is already running.",
      );
    }
    const jobId = createJobId();
    set({
      [options.flag]: true,
      error: null,
      lastResult: null,
      activeJob: createInitialActiveJob(
        jobId,
        options.kind,
        options.stepTotal,
        options.total,
      ),
    } as Partial<UpdateCenterState>);

    let unlisten: (() => void) | undefined;
    let result: TResult;
    try {
      if (isTauriRuntime()) {
        unlisten = await listen<UpdateCenterJobProgressPayload>(
          UPDATE_CENTER_JOB_PROGRESS_EVENT,
          (event) => {
            if (event.payload.jobId !== jobId) return;
            set((state) => {
              const current = state.activeJob;
              if (!current || current.jobId !== jobId) return state;
              return {
                activeJob: mergeUpdateCenterJobProgress(current, event.payload),
              };
            });
          },
        );
        result = await options.execute(jobId);
      } else {
        result = options.fallbackResult();
      }
    } catch (err) {
      const errorValue = backendErrorStateValue(err);
      set((state) => ({
        error: String(err),
        [options.flag]: false,
        activeJob: state.activeJob?.jobId === jobId ? null : state.activeJob,
        lastResult: buildExecutionSummary(
          options.kind,
          0,
          0,
          false,
          [],
          errorValue,
        ),
      }));
      throw err;
    } finally {
      try {
        unlisten?.();
      } catch {
        // Listener disposal must not replace job outcome.
      }
    }

    const summary = options.summarize(result);
    set((state) =>
      state.activeJob?.jobId === jobId
        ? {
            activeJob: {
              ...state.activeJob,
              status: "running",
              phase: "reloading",
              currentItem: null,
              batchIndex: null,
              batchTotal: null,
              subCompleted: null,
              subTotal: null,
            },
          }
        : state,
    );

    try {
      await get().loadInventory(options.scope);
      set((state) => ({
        [options.flag]: false,
        requiresInventoryReload: false,
        activeJob: state.activeJob?.jobId === jobId ? null : state.activeJob,
        lastResult: summary,
      }));
      return result;
    } catch (refreshErr) {
      set((state) => ({
        error: String(refreshErr),
        [options.flag]: false,
        requiresInventoryReload: true,
        activeJob: state.activeJob?.jobId === jobId ? null : state.activeJob,
        lastResult: summary,
      }));
      throw refreshErr;
    }
  }

  return {
    inventory: null,
    isRefreshing: false,
    retryingRepositoryIds: [],
    refreshProgress: null,
    isApplying: false,
    isForcing: false,
    activeJob: null,
    lastResult: null,
    lastRefreshedAt: null,
    isDialogOpen: false,
    activeTab: "updatable",
    refreshContext: { repositoryIds: [], skillIds: [], agentIds: [] },
    refreshMode: "sync",
    error: null,
    requiresInventoryReload: false,

    async refresh(scope) {
      const operationId = createRefreshOperationId();
      set({
        isRefreshing: true,
        error: null,
        lastResult: null,
        refreshProgress: {
          operationId,
          phase: "preparing",
          total: 0,
          completed: 0,
          activeRepositories: [],
        },
      });
      let unlisten: (() => void) | undefined;
      try {
        if (!isTauriRuntime()) {
          const inventory = emptyInventory();
          set({
            inventory,
            lastRefreshedAt: new Date().toISOString(),
            isRefreshing: false,
            refreshProgress: null,
            requiresInventoryReload: false,
          });
          return inventory;
        }
        unlisten = await listen<SkillUpdateInventoryProgressPayload>(
          UPDATE_INVENTORY_PROGRESS_EVENT,
          (event) => {
            if (event.payload.operationId !== operationId) return;
            set((state) => {
              const current = state.refreshProgress;
              if (!current || current.operationId !== operationId) return state;
              return {
                refreshProgress: mergeInventoryRefreshProgress(
                  current,
                  event.payload,
                ),
              };
            });
          },
        );
        const inventory = await invoke("refresh_skill_update_inventory", {
          scope: { ...scope, cachePolicy: scope.cachePolicy ?? "bypass" },
          operationId,
        });
        set({
          inventory,
          lastRefreshedAt: new Date().toISOString(),
          isRefreshing: false,
          requiresInventoryReload: false,
        });
        return inventory;
      } catch (err) {
        set({ error: backendErrorStateValue(err), isRefreshing: false });
        throw err;
      } finally {
        try {
          unlisten?.();
        } catch {
          // Listener disposal must not replace the completed refresh result.
        }
        set((state) =>
          state.refreshProgress?.operationId === operationId
            ? { refreshProgress: null }
            : state,
        );
      }
    },

    async retryRepositories(repositoryIds, scope, options) {
      const targets = [...new Set(repositoryIds)].filter(Boolean);
      if (targets.length === 0) return { succeeded: [], failed: [] };
      if (!isTauriRuntime()) {
        return { succeeded: targets, failed: [] };
      }

      const operationId = createRefreshOperationId();
      set((state) => ({
        error: null,
        lastResult: null,
        retryingRepositoryIds: [
          ...new Set([...state.retryingRepositoryIds, ...targets]),
        ],
        refreshProgress: {
          operationId,
          phase: "preparing",
          total: targets.length,
          completed: 0,
          activeRepositories: [],
        },
      }));
      let unlisten: (() => void) | undefined;
      try {
        unlisten = await listen<SkillUpdateInventoryProgressPayload>(
          UPDATE_INVENTORY_PROGRESS_EVENT,
          (event) => {
            if (event.payload.operationId !== operationId) return;
            set((state) => {
              const current = state.refreshProgress;
              if (!current || current.operationId !== operationId) return state;
              return {
                refreshProgress: mergeInventoryRefreshProgress(
                  current,
                  event.payload,
                ),
              };
            });
          },
        );
        const inventory = await invoke("retry_failed_update_repositories", {
          scope: { ...scope, cachePolicy: scope.cachePolicy ?? "bypass" },
          repositoryIds: targets,
          modeOverride: options?.mode ?? null,
          operationId,
        });
        set({ inventory, lastRefreshedAt: new Date().toISOString() });
        const stillFailing = new Set(
          inventory.failedRepositories.map((item) => item.repositoryId),
        );
        return {
          succeeded: targets.filter((id) => !stillFailing.has(id)),
          failed: targets.filter((id) => stillFailing.has(id)),
        };
      } catch (err) {
        set({ error: backendErrorStateValue(err) });
        throw err;
      } finally {
        try {
          unlisten?.();
        } catch {
          // Listener disposal must not replace the retry outcome.
        }
        set((state) => ({
          retryingRepositoryIds: state.retryingRepositoryIds.filter(
            (id) => !targets.includes(id),
          ),
          refreshProgress:
            state.refreshProgress?.operationId === operationId
              ? null
              : state.refreshProgress,
        }));
      }
    },

    async apply(decisions, scope) {
      const kind: UpdateCenterJobKind = isLeftoverOnlyDecisions(decisions)
        ? "cleanup_leftovers"
        : "apply";
      return runTrackedWriteJob({
        flag: "isApplying",
        kind,
        stepTotal: countPlannedApplySteps(decisions),
        total: countPlannedApplyItems(decisions),
        scope,
        execute: (jobId) =>
          invoke("apply_skill_update_decisions", { jobId, decisions }),
        fallbackResult: emptyApplyResult,
        summarize: (result) => {
          const succeeded =
            result.updatedSkillIds.length +
            result.keptMissingSkillIds.length +
            result.deletedSkillIds.length +
            result.importedSkillIds.length +
            result.skippedAdditions.length +
            result.unskippedAdditions.length +
            result.removedPlatformDuplicatePaths.length +
            result.removedDeletedPlatformCopyPaths.length;
          return buildExecutionSummary(
            kind,
            succeeded,
            0,
            Boolean(result.cancelled),
            result.failures.map((failure) => ({
              identifier: failure.identifier || "batch",
              step: failure.step,
              errorCode: failure.errorCode ?? null,
              error: failure.error,
            })),
          );
        },
      });
    },

    async clear(scope) {
      if (isTauriRuntime()) {
        await invoke("clear_skill_update_inventory", { scope: scope ?? null });
      }
      set({ inventory: emptyInventory(), lastResult: null });
    },

    async loadInventory(scope) {
      if (!isTauriRuntime()) {
        set({ inventory: emptyInventory() });
        return;
      }
      const inventory = await invoke("get_skill_update_inventory", {
        scope: scope ?? null,
      });
      set({ inventory, requiresInventoryReload: false });
    },

    async scanDuplicates(agentIds) {
      if (!isTauriRuntime()) return;
      const platformDuplicates = await invoke(
        "scan_platform_duplicate_skills",
        {
          agentIds: agentIds ?? null,
        },
      );
      set((state) => ({
        inventory: state.inventory
          ? { ...state.inventory, platformDuplicates }
          : { ...emptyInventory(), platformDuplicates },
      }));
    },

    async scanDeletedPlatformCopies(agentIds) {
      if (!isTauriRuntime()) return;
      const deletedPlatformCopies = await invoke(
        "scan_deleted_platform_copies",
        {
          agentIds: agentIds ?? null,
        },
      );
      set((state) => ({
        inventory: state.inventory
          ? { ...state.inventory, deletedPlatformCopies }
          : { ...emptyInventory(), deletedPlatformCopies },
      }));
    },

    async forceUpdateSkills(request, scope) {
      const total = new Set(request.skillIds.filter(Boolean)).size;
      return runTrackedWriteJob({
        flag: "isForcing",
        kind: "force_update",
        stepTotal: 3,
        total,
        scope,
        execute: (jobId) =>
          invoke("force_update_central_skills", { jobId, request }),
        fallbackResult: () => ({
          overwritten: [],
          skipped: [],
          failed: [],
          cancelled: false,
        }),
        summarize: (result) =>
          buildExecutionSummary(
            "force_update",
            result.overwritten.length,
            result.skipped.length,
            Boolean(result.cancelled),
            result.failed.map((failure) => ({
              identifier: failure.skillId || "batch",
              step: "force_update",
              error: failure.error,
            })),
          ),
      });
    },

    async forceMirrorRepositories(request, scope) {
      return runTrackedWriteJob({
        flag: "isForcing",
        kind: "force_mirror",
        stepTotal: 2,
        total: 0,
        scope,
        execute: (jobId) =>
          invoke("force_mirror_central_repositories", { jobId, request }),
        fallbackResult: () => ({
          overwritten: [],
          imported: [],
          deleted: { succeeded: [], failed: [] },
          skipped: [],
          failedRepositories: [],
          failedItems: [],
          cancelled: false,
        }),
        summarize: (result) => {
          const succeeded =
            result.overwritten.length +
            result.imported.length +
            result.deleted.succeeded.length;
          const failures: UpdateCenterFailureSummaryItem[] = [
            ...result.failedItems.map((failure) => ({
              identifier: failure.skillId || "batch",
              step: "force_mirror",
              error: failure.error,
            })),
            ...result.deleted.failed.map((failure) => ({
              identifier: failure.skill_id || "batch",
              step: "delete_missing",
              error: failure.error,
            })),
          ];
          return buildExecutionSummary(
            "force_mirror",
            succeeded,
            result.skipped.length,
            Boolean(result.cancelled),
            failures,
          );
        },
      });
    },

    async cancelActiveJob() {
      if (!isTauriRuntime()) return;
      const job = get().activeJob;
      if (
        !job ||
        job.status === "cancelling" ||
        isTerminalJobStatus(job.status)
      ) {
        return;
      }
      const jobId = job.jobId;
      set((state) =>
        state.activeJob?.jobId === jobId
          ? {
              activeJob: {
                ...state.activeJob,
                status: "cancelling",
              },
            }
          : state,
      );
      try {
        await invoke("cancel_central_skill_updates", { jobId });
      } catch (err) {
        set((state) =>
          state.activeJob?.jobId === jobId
            ? { error: backendErrorStateValue(err) }
            : state,
        );
        throw err;
      }
    },

    dismissLastResult() {
      set({ lastResult: null });
    },

    openDialog(tab, context) {
      set((state) => ({
        isDialogOpen: true,
        activeTab: tab ?? "updatable",
        refreshContext: normalizeRefreshContext(context),
        refreshMode: normalizeUpdateCheckMode(
          context?.mode ?? state.refreshMode,
        ),
        lastResult:
          state.isApplying || state.isForcing ? state.lastResult : null,
      }));
    },
    closeDialog() {
      set({ isDialogOpen: false });
    },
    setActiveTab(tab) {
      set({ activeTab: tab });
    },
    setRefreshMode(mode) {
      set({ refreshMode: normalizeUpdateCheckMode(mode) });
    },
  };
});

export function selectSkillInventoryFlags(
  state: UpdateCenterState,
  skillId: string,
): SkillInventoryFlags {
  return selectSkillInventoryFlagsFromInventory(state.inventory, skillId);
}

export function selectSkillInventoryFlagsFromInventory(
  inventory: SkillUpdateInventory | null,
  skillId: string,
): SkillInventoryFlags {
  if (!inventory) return EMPTY_FLAGS;
  return {
    hasUpdate: inventory.updatable.some(
      (entry) => entry.state.skill_id === skillId,
    ),
    isMissing: inventory.remoteMissing.some(
      (entry) => entry.state.skill_id === skillId,
    ),
    isAdded: inventory.remoteAdded.some((entry) => entry.skillId === skillId),
    hasDuplicate: inventory.platformDuplicates.some(
      (entry) => entry.skillId === skillId,
    ),
    isOrphan:
      inventory.orphans.some((entry) => entry.skillId === skillId) ||
      (inventory.deletedPlatformCopies ?? []).some(
        (entry) => entry.skillId === skillId,
      ),
  };
}
