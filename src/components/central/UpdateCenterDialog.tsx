import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type MutableRefObject,
} from "react";
import { useTranslation } from "react-i18next";
import {
  useInRouterContext,
  useNavigate,
  type NavigateFunction,
} from "react-router-dom";
import { toast } from "sonner";

import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { BatchDeleteCentralSkillsDialog } from "@/components/central/BatchDeleteCentralSkillsDialog";
import { formatBackendError } from "@/lib/backendError";
import { isTauriRuntime } from "@/lib/ipc";
import { useCentralSkillsStore } from "@/stores/centralSkillsStore";
import { usePlatformStore } from "@/stores/platformStore";
import {
  useUpdateCenterStore,
  type UpdateCenterTab,
} from "@/stores/updateCenterStore";
import type {
  BatchDeleteCentralSkillPreviewResult,
  BatchDeleteCentralSkillRequest,
} from "@/types";
import type {
  SkillRefreshMode,
  SkillRefreshScope,
  SkillRefreshScopeKind,
  SkillUpdateApplyFailure,
} from "@/types/skillUpdateInventory";
import type { UpdatableRowState } from "@/components/central/updateCenter/UpdatableTabPanel";
import {
  UpdateCenterTabContent,
  type UpdateCenterTabHandlers,
} from "@/components/central/updateCenter/UpdateCenterTabContent";
import { UpdateCenterFooter } from "@/components/central/updateCenter/UpdateCenterFooter";
import { UpdateCenterProgressPanel } from "@/components/central/updateCenter/UpdateCenterProgressPanel";
import { UpdateCenterToolbar } from "@/components/central/updateCenter/UpdateCenterToolbar";
import {
  buildDecisions,
  buildDeletedPlatformCopyCleanupDecisions,
  buildInitialState,
  countDeletedPlatformCopyPaths,
  countDecisionSelections,
  countsFromInventory,
  emptyDecisionState,
  inventorySignature,
  summarizeDecisionSelections,
  type DecisionState,
} from "@/components/central/updateCenter/decisionAggregation";
import {
  buildRefreshScope,
  coerceRefreshScopeKind,
  isRefreshScopeEnabled,
} from "@/lib/updateCenterRefreshScope";
import {
  buildRepositorySourceDisplayMap,
  buildSkillConflictSourceMap,
} from "@/lib/centralConflictSource";

const TAB_ORDER: readonly UpdateCenterTab[] = [
  "updatable",
  "added",
  "missing",
  "failed",
  "unsupported",
  "duplicates",
  "deletedPlatformCopies",
  "orphans",
] as const;

function RouterNavigateBridge({
  navigateRef,
}: {
  navigateRef: MutableRefObject<NavigateFunction | null>;
}) {
  const navigate = useNavigate();
  useEffect(() => {
    navigateRef.current = navigate;
    return () => {
      navigateRef.current = null;
    };
  }, [navigate, navigateRef]);
  return null;
}

export function UpdateCenterDialog() {
  const { t } = useTranslation();
  const inRouter = useInRouterContext();
  const navigateRef = useRef<NavigateFunction | null>(null);

  function formatApplyFailure(failure: SkillUpdateApplyFailure): string {
    const message = formatBackendError(
      {
        code: failure.errorCode ?? "central_updates.item_failure",
        message: t("backendErrors.central_updates.item_failed"),
        retryable: false,
      },
      t,
    );
    return t("central.updateCenter.failureToast", {
      identifier: failure.identifier || "batch",
      error: message,
    });
  }
  const inventory = useUpdateCenterStore((state) => state.inventory);
  const isDialogOpen = useUpdateCenterStore((state) => state.isDialogOpen);
  const isRefreshing = useUpdateCenterStore((state) => state.isRefreshing);
  const refreshProgress = useUpdateCenterStore(
    (state) => state.refreshProgress,
  );
  const isApplying = useUpdateCenterStore((state) => state.isApplying);
  const isForcing = useUpdateCenterStore((state) => state.isForcing);
  const activeJob = useUpdateCenterStore((state) => state.activeJob);
  const lastResult = useUpdateCenterStore((state) => state.lastResult);
  const activeTab = useUpdateCenterStore((state) => state.activeTab);
  const refreshContext = useUpdateCenterStore((state) => state.refreshContext);
  const refreshMode = useUpdateCenterStore((state) => state.refreshMode);
  const lastRefreshedAt = useUpdateCenterStore(
    (state) => state.lastRefreshedAt,
  );
  const error = useUpdateCenterStore((state) => state.error);
  const closeDialog = useUpdateCenterStore((state) => state.closeDialog);
  const refresh = useUpdateCenterStore((state) => state.refresh);
  const retryRepositories = useUpdateCenterStore(
    (state) => state.retryRepositories,
  );
  const retryingRepositoryIds = useUpdateCenterStore(
    (state) => state.retryingRepositoryIds,
  );
  const apply = useUpdateCenterStore((state) => state.apply);
  const clear = useUpdateCenterStore((state) => state.clear);
  const forceUpdateSkills = useUpdateCenterStore(
    (state) => state.forceUpdateSkills,
  );
  const forceMirrorRepositories = useUpdateCenterStore(
    (state) => state.forceMirrorRepositories,
  );
  const cancelActiveJob = useUpdateCenterStore(
    (state) => state.cancelActiveJob,
  );
  const dismissLastResult = useUpdateCenterStore(
    (state) => state.dismissLastResult,
  );
  const setActiveTab = useUpdateCenterStore((state) => state.setActiveTab);
  const setRefreshMode = useUpdateCenterStore((state) => state.setRefreshMode);
  const skills = useCentralSkillsStore((state) => state.skills ?? []);
  const agents = useCentralSkillsStore((state) => state.agents ?? []);
  const repositories = useCentralSkillsStore(
    (state) => state.repositories ?? [],
  );
  const isDeleting = useCentralSkillsStore((state) => state.isDeleting);
  const loadCentralSkills = useCentralSkillsStore(
    (state) => state.loadCentralSkills,
  );
  const loadUnknownSourceResetPreview = useCentralSkillsStore(
    (state) => state.loadUnknownSourceResetPreview,
  );
  const resetUnknownSourceSkills = useCentralSkillsStore(
    (state) => state.resetUnknownSourceSkills,
  );
  const refreshCounts = usePlatformStore((state) => state.refreshCounts);

  const [scopeKind, setScopeKind] = useState<SkillRefreshScopeKind>("all");
  const [decisions, setDecisions] = useState<DecisionState>(emptyDecisionState);
  const [isCleaningLeftovers, setIsCleaningLeftovers] = useState(false);
  const [isResetDialogOpen, setIsResetDialogOpen] = useState(false);
  const [resetPreview, setResetPreview] =
    useState<BatchDeleteCentralSkillPreviewResult | null>(null);
  const [resetSkillIds, setResetSkillIds] = useState<string[]>([]);
  const [isResetPreviewLoading, setIsResetPreviewLoading] = useState(false);
  const [resetError, setResetError] = useState<string | null>(null);
  const existingSkillSources = useMemo(
    () => buildSkillConflictSourceMap(skills),
    [skills],
  );
  const repositorySources = useMemo(
    () => buildRepositorySourceDisplayMap(repositories),
    [repositories],
  );

  const inventoryKey = useMemo(
    () => inventorySignature(inventory),
    [inventory],
  );
  const inventoryRef = useRef(inventory);

  useEffect(() => {
    inventoryRef.current = inventory;
  }, [inventory, inventoryKey]);

  useEffect(() => {
    if (!isDialogOpen) return;
    setDecisions(buildInitialState(inventoryRef.current, scopeKind));
  }, [isDialogOpen, inventoryKey, scopeKind]);

  const counts = countsFromInventory(inventory);
  const scopeEnabled = useMemo(
    () => ({
      all: true,
      repositories: isRefreshScopeEnabled("repositories", refreshContext),
      platform: isRefreshScopeEnabled("platform", refreshContext),
      skills: isRefreshScopeEnabled("skills", refreshContext),
    }),
    [refreshContext],
  );
  const totalSelected = useMemo(
    () => countDecisionSelections(decisions, inventory),
    [decisions, inventory],
  );
  const deletedPlatformCopyPathCount = useMemo(
    () => countDeletedPlatformCopyPaths(inventory),
    [inventory],
  );
  const selectionSummary = useMemo(
    () => summarizeDecisionSelections(decisions, inventory),
    [decisions, inventory],
  );
  const selectedUpdateIds = useMemo(() => {
    if (!inventory) return [];
    return inventory.updatable
      .map((item) => item.state.skill_id)
      .filter((skillId) => decisions.updatable[skillId]?.selected);
  }, [decisions.updatable, inventory]);

  useEffect(() => {
    if (!isDialogOpen) return;
    const next = coerceRefreshScopeKind(scopeKind, refreshContext);
    if (next !== scopeKind) {
      setScopeKind(next);
    }
  }, [isDialogOpen, refreshContext, scopeKind]);

  useEffect(() => {
    if (!isDialogOpen) return;
    if (refreshContext.agentIds.length > 0) {
      setScopeKind("platform");
    } else if (refreshContext.repositoryIds.length > 0) {
      setScopeKind("repositories");
    } else if (refreshContext.skillIds.length > 0) {
      setScopeKind("skills");
    } else {
      setScopeKind("all");
    }
  }, [isDialogOpen, refreshContext]);

  const isWriteRunning = isApplying || isForcing;
  const isCancelling = activeJob?.status === "cancelling";

  function currentRefreshScope(): SkillRefreshScope {
    return buildRefreshScope(scopeKind, refreshContext, refreshMode);
  }

  async function syncBackgroundViews() {
    if (!isTauriRuntime()) return;
    if (loadCentralSkills) {
      try {
        await loadCentralSkills({ throwOnError: true });
      } catch (err) {
        toast.error(
          t("central.refreshError", { error: formatBackendError(err, t) }),
        );
      }
    }
    if (refreshCounts) {
      try {
        await refreshCounts();
      } catch (err) {
        toast.error(
          t("central.refreshError", { error: formatBackendError(err, t) }),
        );
      }
    }
  }

  async function handleCancelExecution() {
    try {
      await cancelActiveJob();
    } catch (err) {
      toast.error(formatBackendError(err, t));
    }
  }

  function handleRefresh() {
    const scope = currentRefreshScope();
    void refresh(scope);
  }

  function handleClear() {
    void clear(currentRefreshScope());
  }

  async function handleApplySelected() {
    if (!inventory) return;
    const scope = currentRefreshScope();
    const payload = buildDecisions(
      decisions,
      inventory,
      scope.kind === "platform" ? (scope.agentIds ?? []) : undefined,
    );
    try {
      const result = await apply(payload, scope);
      void syncBackgroundViews();
      const succeeded =
        result.updatedSkillIds.length +
        result.keptMissingSkillIds.length +
        result.deletedSkillIds.length +
        result.importedSkillIds.length +
        result.skippedAdditions.length +
        result.unskippedAdditions.length +
        result.removedPlatformDuplicatePaths.length +
        result.removedDeletedPlatformCopyPaths.length;
      const failedCount = result.failures.length;
      if (result.cancelled) {
        toast.info(
          t("central.updateCenter.applyCancelled", {
            succeeded,
            failed: failedCount,
          }),
        );
      } else if (failedCount === 0) {
        toast.success(
          t("central.updateCenter.applySuccess", { count: succeeded }),
        );
      } else {
        toast.error(
          t("central.updateCenter.applyPartialFailure", {
            succeeded,
            failed: failedCount,
          }),
        );
        for (const failure of result.failures.slice(0, 3)) {
          toast.error(formatApplyFailure(failure));
        }
      }
    } catch (err) {
      toast.error(
        t("central.updateCenter.applyError", {
          error: formatBackendError(err, t),
        }),
      );
    }
  }

  async function handleCleanAllDeletedPlatformCopies() {
    if (!inventory || deletedPlatformCopyPathCount === 0) return;
    const confirmed = window.confirm(
      t("central.updateCenter.deletedPlatformCopies.cleanupAllConfirm", {
        count: deletedPlatformCopyPathCount,
      }),
    );
    if (!confirmed) return;
    const scope = currentRefreshScope();
    const payload = buildDeletedPlatformCopyCleanupDecisions(
      inventory,
      scope.kind === "platform" ? (scope.agentIds ?? []) : undefined,
    );
    setIsCleaningLeftovers(true);
    try {
      const result = await apply(payload, scope);
      void syncBackgroundViews();
      const succeeded = result.removedDeletedPlatformCopyPaths.length;
      const failedCount = result.failures.length;
      if (result.cancelled) {
        toast.info(
          t("central.updateCenter.deletedPlatformCopies.cleanupAllCancelled", {
            succeeded,
            failed: failedCount,
          }),
        );
      } else if (failedCount === 0) {
        toast.success(
          t("central.updateCenter.deletedPlatformCopies.cleanupAllSuccess", {
            count: succeeded,
          }),
        );
      } else {
        toast.error(
          t("central.updateCenter.deletedPlatformCopies.cleanupAllPartial", {
            succeeded,
            failed: failedCount,
          }),
        );
        for (const failure of result.failures.slice(0, 3)) {
          toast.error(formatApplyFailure(failure));
        }
      }
    } catch (err) {
      toast.error(
        t("central.updateCenter.deletedPlatformCopies.cleanupAllError", {
          error: formatBackendError(err, t),
        }),
      );
    } finally {
      setIsCleaningLeftovers(false);
    }
  }

  async function handleRetryRepositories(
    repositoryIds: string[],
    mode?: SkillRefreshMode,
  ) {
    if (repositoryIds.length === 0) return;
    try {
      const result = await retryRepositories(
        repositoryIds,
        currentRefreshScope(),
        mode ? { mode } : undefined,
      );
      if (result.failed.length === 0) {
        toast.success(
          t("central.updateCenter.failed.retrySuccess", {
            count: result.succeeded.length,
          }),
        );
      } else {
        toast.error(
          t("central.updateCenter.failed.retryPartial", {
            succeeded: result.succeeded.length,
            failed: result.failed.length,
          }),
        );
      }
    } catch (err) {
      toast.error(
        t("central.updateCenter.failed.retryError", {
          error: formatBackendError(err, t),
        }),
      );
    }
  }

  async function handleForceUpdateSelected() {
    if (selectedUpdateIds.length === 0) return;
    const confirmed = window.confirm(
      t("central.updateCenter.forceUpdateConfirm", {
        count: selectedUpdateIds.length,
      }),
    );
    if (!confirmed) return;
    const scope = currentRefreshScope();
    try {
      const result = await forceUpdateSkills(
        { skillIds: selectedUpdateIds, refreshCopyInstallations: true },
        scope,
      );
      void syncBackgroundViews();
      if (result.cancelled) {
        toast.info(
          t("central.updateCenter.forceUpdateCancelled", {
            count: result.overwritten.length,
          }),
        );
      } else {
        toast.success(
          t("central.updateCenter.forceUpdateSuccess", {
            count: result.overwritten.length,
          }),
        );
        for (const failure of result.failed.slice(0, 3)) {
          toast.error(`${failure.skillId}: ${failure.error}`);
        }
      }
    } catch (err) {
      toast.error(
        t("central.updateCenter.forceUpdateError", {
          error: formatBackendError(err, t),
        }),
      );
    }
  }

  async function handleForceMirrorRepositories() {
    const repositoryIds = refreshContext.repositoryIds;
    if (scopeKind !== "repositories" || repositoryIds.length === 0) return;
    const confirmed = window.confirm(
      t("central.updateCenter.forceMirrorConfirm", {
        repositories: repositoryIds.length,
        updates: inventory?.updatable.length ?? 0,
        additions: inventory?.remoteAdded.length ?? 0,
        deletes: inventory?.remoteMissing.length ?? 0,
      }),
    );
    if (!confirmed) return;
    const scope = currentRefreshScope();
    try {
      const result = await forceMirrorRepositories(
        {
          repositoryIds,
          overwriteTracked: true,
          importAdded: true,
          deleteMissing: true,
          removeCopyInstallationsForDeleted: true,
        },
        scope,
      );
      void syncBackgroundViews();
      if (result.cancelled) {
        toast.info(
          t("central.updateCenter.forceMirrorCancelled", {
            overwritten: result.overwritten.length,
            imported: result.imported.length,
            deleted: result.deleted.succeeded.length,
          }),
        );
      } else {
        toast.success(
          t("central.updateCenter.forceMirrorSuccess", {
            overwritten: result.overwritten.length,
            imported: result.imported.length,
            deleted: result.deleted.succeeded.length,
          }),
        );
        for (const failure of result.failedItems.slice(0, 3)) {
          toast.error(`${failure.skillId}: ${failure.error}`);
        }
      }
    } catch (err) {
      toast.error(
        t("central.updateCenter.forceMirrorError", {
          error: formatBackendError(err, t),
        }),
      );
    }
  }

  function handleResetDialogOpenChange(open: boolean) {
    setIsResetDialogOpen(open);
    if (!open) {
      setResetPreview(null);
      setResetSkillIds([]);
      setResetError(null);
      setIsResetPreviewLoading(false);
    }
  }

  async function handleResetUnknownSource() {
    setResetPreview(null);
    setResetSkillIds([]);
    setResetError(null);
    setIsResetDialogOpen(true);
    setIsResetPreviewLoading(true);
    try {
      const preview = await loadUnknownSourceResetPreview();
      setResetSkillIds(preview.skillIds);
      setResetPreview(preview.preview);
    } catch (err) {
      const message = t("central.updateCenter.resetUnknownSourcePreviewError", {
        error: formatBackendError(err, t),
      });
      setResetError(message);
      toast.error(message);
    } finally {
      setIsResetPreviewLoading(false);
    }
  }

  async function handleResetUnknownSourceConfirm(
    requests: BatchDeleteCentralSkillRequest[],
  ) {
    const removeCopyAgentIds = Array.from(
      new Set(requests.flatMap((request) => request.remove_agent_ids)),
    );
    try {
      const result = await resetUnknownSourceSkills(
        requests.map((request) => request.skill_id),
        removeCopyAgentIds,
      );
      try {
        await refreshCounts();
      } catch (err) {
        toast.error(
          t("central.refreshError", {
            error: formatBackendError(err, t),
          }),
        );
      }
      if (result.failed.length > 0) {
        const itemMessages = result.failed.map((item) => {
          const formatted = formatBackendError(
            item.error_code ? `${item.error_code}:${item.error}` : item.error,
            t,
          );
          return `${item.skill_id}: ${formatted}`;
        });
        setResetError(itemMessages.join("\n"));
        toast.error(
          t("central.updateCenter.resetUnknownSourcePartial", {
            succeeded: result.succeeded.length,
            failed: result.failed.length,
          }),
        );
        return result;
      }
      toast.success(
        t("central.updateCenter.resetUnknownSourceSuccess", {
          count: result.succeeded.length,
        }),
      );
      handleResetDialogOpenChange(false);
      return result;
    } catch (err) {
      const message = t("central.updateCenter.resetUnknownSourceError", {
        error: formatBackendError(err, t),
      });
      setResetError(message);
      toast.error(message);
      return { succeeded: [], failed: [] };
    }
  }

  const handlers: UpdateCenterTabHandlers = {
    updateUpdatable(skillId, patch) {
      setDecisions((current) => ({
        ...current,
        updatable: {
          ...current.updatable,
          [skillId]: {
            ...(current.updatable[skillId] ?? { selected: false }),
            ...patch,
          },
        },
      }));
    },
    toggleAllUpdatable(selected) {
      if (!inventory) return;
      setDecisions((current) => {
        const next: Record<string, UpdatableRowState> = {};
        for (const item of inventory.updatable) {
          next[item.state.skill_id] = { selected };
        }
        return { ...current, updatable: next };
      });
    },
    updateAdded(key, patch) {
      setDecisions((current) => ({
        ...current,
        added: {
          ...current.added,
          [key]: {
            ...(current.added[key] ?? {
              selected: true,
              resolution: "overwrite",
              renamedSkillId: "",
            }),
            ...patch,
          },
        },
      }));
    },
    updateMissing(skillId, patch) {
      setDecisions((current) => ({
        ...current,
        missing: {
          ...current.missing,
          [skillId]: {
            ...(current.missing[skillId] ?? {
              decision: "keep",
              removeAgentIds: [],
            }),
            ...patch,
          },
        },
      }));
    },
    updateDuplicates(key, patch) {
      setDecisions((current) => ({
        ...current,
        duplicates: {
          ...current.duplicates,
          [key]: {
            ...(current.duplicates[key] ?? { selectedPaths: [] }),
            ...patch,
          },
        },
      }));
    },
    updateDeletedPlatformCopies(key, patch) {
      setDecisions((current) => ({
        ...current,
        deletedPlatformCopies: {
          ...current.deletedPlatformCopies,
          [key]: {
            ...(current.deletedPlatformCopies[key] ?? { selectedPaths: [] }),
            ...patch,
          },
        },
      }));
    },
    retryRepositories(repositoryIds, mode) {
      void handleRetryRepositories(repositoryIds, mode);
    },
    openGitHubTokenSettings() {
      closeDialog();
      navigateRef.current?.("/settings/integrations#github-pat-section");
    },
    resetUnknownSource() {
      void handleResetUnknownSource();
    },
  };

  return (
    <>
    {inRouter ? <RouterNavigateBridge navigateRef={navigateRef} /> : null}
    <Dialog
      open={isDialogOpen}
      disablePointerDismissal={isWriteRunning}
      onOpenChange={(open) => {
        if (!open && !isWriteRunning) closeDialog();
      }}
    >
      <DialogContent
        className="sm:max-w-5xl"
        showCloseButton={!isWriteRunning}
      >
        <DialogHeader>
          <DialogTitle>{t("central.updateCenter.title")}</DialogTitle>
        </DialogHeader>

        <DialogBody className="space-y-4">
          <UpdateCenterToolbar
            scopeKind={scopeKind}
            onScopeKindChange={setScopeKind}
            refreshMode={refreshMode}
            onRefreshModeChange={setRefreshMode}
            isRefreshing={isRefreshing}
            onRefresh={handleRefresh}
            lastRefreshedAt={lastRefreshedAt}
            activeTab={activeTab}
            onTabChange={setActiveTab}
            tabOrder={TAB_ORDER}
            counts={counts}
            scopeEnabled={scopeEnabled}
          />

          <div className="bg-accent min-h-[20rem] rounded-inner p-4 text-sm">
            {error ? (
              <p className="mb-2 text-xs text-destructive-text" role="alert">
                {formatBackendError(error, t)}
              </p>
            ) : null}
            <UpdateCenterTabContent
              tab={activeTab}
              inventory={inventory}
              decisions={decisions}
              handlers={handlers}
              existingSkillSources={existingSkillSources}
              repositorySources={repositorySources}
              retryingRepositoryIds={retryingRepositoryIds}
              actionsDisabled={
                isRefreshing || isApplying || isForcing || isDeleting
              }
            />
          </div>
        </DialogBody>

        <UpdateCenterProgressPanel
          activeJob={activeJob}
          refreshProgress={refreshProgress}
          isRefreshing={isRefreshing}
          retryingCount={retryingRepositoryIds.length}
          lastResult={lastResult}
          onDismissResult={dismissLastResult}
        />

        <UpdateCenterFooter
          hasInventory={Boolean(inventory)}
          isRefreshing={isRefreshing}
          isApplying={isApplying}
          isForcing={isForcing}
          isWriteRunning={isWriteRunning}
          isCancelling={isCancelling}
          isCleaningLeftovers={isCleaningLeftovers}
          canForceMirror={
            scopeKind === "repositories" &&
            refreshContext.repositoryIds.length > 0
          }
          selectedUpdateCount={selectedUpdateIds.length}
          deletedPlatformCopyPathCount={deletedPlatformCopyPathCount}
          totalSelected={totalSelected}
          selectionSummary={selectionSummary}
          onClear={handleClear}
          onForceUpdate={() => void handleForceUpdateSelected()}
          onCleanLeftovers={() => void handleCleanAllDeletedPlatformCopies()}
          onForceMirror={() => void handleForceMirrorRepositories()}
          onCancelExecution={() => void handleCancelExecution()}
          onClose={closeDialog}
          onApplySelected={() => void handleApplySelected()}
        />
      </DialogContent>
    </Dialog>
    <BatchDeleteCentralSkillsDialog
      open={isResetDialogOpen}
      onOpenChange={handleResetDialogOpenChange}
      skillIds={resetSkillIds}
      preview={resetPreview}
      agents={agents}
      isPreviewLoading={isResetPreviewLoading}
      isDeleting={isDeleting}
      error={resetError}
      title={t("central.updateCenter.resetUnknownSource")}
      description={t("central.updateCenter.resetUnknownSourceDesc")}
      dangerTitle={t("central.updateCenter.resetUnknownSourceDanger", {
        count: resetPreview?.previews.length ?? resetSkillIds.length,
      })}
      confirmLabel={t("central.updateCenter.resetUnknownSourceConfirm", {
        count: resetPreview?.previews.length ?? resetSkillIds.length,
      })}
      confirmTestId="confirm-reset-unknown-source-skills"
      onConfirm={handleResetUnknownSourceConfirm}
    />
    </>
  );
}
