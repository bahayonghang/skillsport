import { Loader2, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { DialogFooter } from "@/components/ui/dialog";
import type { DecisionSelectionSummary } from "@/components/central/updateCenter/decisionAggregation";

interface UpdateCenterFooterProps {
  hasInventory: boolean;
  isRefreshing: boolean;
  isApplying: boolean;
  isForcing: boolean;
  isWriteRunning: boolean;
  isCancelling: boolean;
  isCleaningLeftovers: boolean;
  canForceMirror: boolean;
  selectedUpdateCount: number;
  deletedPlatformCopyPathCount: number;
  totalSelected: number;
  selectionSummary: DecisionSelectionSummary;
  onClear: () => void;
  onForceUpdate: () => void;
  onCleanLeftovers: () => void;
  onForceMirror: () => void;
  onCancelExecution: () => void;
  onClose: () => void;
  onApplySelected: () => void;
}

export function UpdateCenterFooter({
  hasInventory,
  isRefreshing,
  isApplying,
  isForcing,
  isWriteRunning,
  isCancelling,
  isCleaningLeftovers,
  canForceMirror,
  selectedUpdateCount,
  deletedPlatformCopyPathCount,
  totalSelected,
  selectionSummary,
  onClear,
  onForceUpdate,
  onCleanLeftovers,
  onForceMirror,
  onCancelExecution,
  onClose,
  onApplySelected,
}: UpdateCenterFooterProps) {
  const { t } = useTranslation();

  return (
    <>
      <DialogFooter>
        <Button
          variant="outline"
          size="sm"
          onClick={onClear}
          disabled={isApplying || isRefreshing || isForcing}
        >
          {t("central.updateCenter.clearInventory")}
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={onForceUpdate}
          disabled={
            isApplying ||
            isRefreshing ||
            isForcing ||
            selectedUpdateCount === 0
          }
        >
          {t("central.updateCenter.forceUpdateSelected", {
            count: selectedUpdateCount,
          })}
        </Button>
        <Button
          variant="destructive"
          size="sm"
          onClick={onCleanLeftovers}
          disabled={
            isApplying ||
            isRefreshing ||
            isForcing ||
            deletedPlatformCopyPathCount === 0 ||
            !hasInventory
          }
        >
          {isCleaningLeftovers ? (
            <>
              <Loader2 className="size-3.5 animate-spin" />
              {t(
                "central.updateCenter.deletedPlatformCopies.cleanupAllApplying",
              )}
            </>
          ) : (
            <>
              <Trash2 className="size-3.5" />
              {t("central.updateCenter.deletedPlatformCopies.cleanupAll", {
                count: deletedPlatformCopyPathCount,
              })}
            </>
          )}
        </Button>
        <Button
          variant="destructive"
          size="sm"
          onClick={onForceMirror}
          disabled={isApplying || isRefreshing || isForcing || !canForceMirror}
        >
          {t("central.updateCenter.forceMirrorRepositories")}
        </Button>
        {isWriteRunning ? (
          <Button
            variant="outline"
            size="sm"
            onClick={onCancelExecution}
            disabled={isCancelling}
            data-testid="update-center-cancel-run"
          >
            {isCancelling
              ? t("central.updateCenter.cancellingExecution")
              : t("central.updateCenter.cancelExecution")}
          </Button>
        ) : (
          <Button variant="outline" size="sm" onClick={onClose}>
            {t("common.cancel")}
          </Button>
        )}
        <Button
          size="sm"
          onClick={onApplySelected}
          disabled={
            isApplying || isForcing || totalSelected === 0 || !hasInventory
          }
        >
          {(isApplying && !isCleaningLeftovers) || isForcing ? (
            <>
              <Loader2 className="size-3.5 animate-spin" />
              {t(
                isForcing
                  ? "central.updateCenter.forcingChanges"
                  : "central.updateCenter.applyingChanges",
              )}
            </>
          ) : (
            t("central.updateCenter.applySelected", { count: totalSelected })
          )}
        </Button>
      </DialogFooter>
      <p className="px-6 pb-4 text-xs text-muted-foreground">
        {t("central.updateCenter.selectionSummary", {
          ...selectionSummary,
        })}
      </p>
    </>
  );
}
