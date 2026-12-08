import { AlertTriangle, Loader2, LoaderCircle, XIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { formatBackendError } from "@/lib/backendError";
import { cn } from "@/lib/utils";
import type {
  SkillUpdateInventoryRefreshProgress,
  UpdateCenterExecutionSummary,
  UpdateCenterFailureSummaryItem,
  UpdateCenterJobProgressPayload,
} from "@/types/skillUpdateInventory";

interface UpdateCenterProgressPanelProps {
  activeJob: UpdateCenterJobProgressPayload | null;
  refreshProgress: SkillUpdateInventoryRefreshProgress | null;
  isRefreshing: boolean;
  retryingCount: number;
  lastResult: UpdateCenterExecutionSummary | null;
  onDismissResult: () => void;
}

export function UpdateCenterProgressPanel({
  activeJob,
  refreshProgress,
  isRefreshing,
  retryingCount,
  lastResult,
  onDismissResult,
}: UpdateCenterProgressPanelProps) {
  if (activeJob) {
    return <ActiveWriteJobPanel job={activeJob} />;
  }
  if (refreshProgress && (isRefreshing || retryingCount > 0)) {
    return (
      <ActiveRefreshPanel
        progress={refreshProgress}
        isRetrying={!isRefreshing && retryingCount > 0}
      />
    );
  }
  if (lastResult) {
    return (
      <ExecutionResultBanner result={lastResult} onDismiss={onDismissResult} />
    );
  }
  return null;
}

function ActiveWriteJobPanel({
  job,
}: {
  job: UpdateCenterJobProgressPayload;
}) {
  const { t } = useTranslation();
  const isCancelling = job.status === "cancelling";
  const isReloading = job.phase === "reloading";
  const determinate = job.total > 0;
  const percent = determinate
    ? isReloading
      ? 100
      : Math.min(100, Math.round((job.completed / job.total) * 100))
    : 0;

  const phaseLabel = t(`central.updateCenter.progress.phase.${job.phase}`);
  const headline = isCancelling
    ? t("central.updateCenter.progress.cancelling")
    : job.stepTotal > 0 && job.stepIndex > 0 && !isReloading
      ? t("central.updateCenter.progress.stepHeadline", {
          step: job.stepIndex,
          totalSteps: job.stepTotal,
          phase: phaseLabel,
        })
      : phaseLabel;

  const detailParts: string[] = [];
  if (job.currentItem) {
    detailParts.push(job.currentItem);
  }
  if (job.batchIndex && job.batchTotal && job.batchTotal > 0) {
    detailParts.push(
      t("central.updateCenter.progress.batchCount", {
        current: job.batchIndex,
        total: job.batchTotal,
      }),
    );
  }
  if (
    job.subTotal &&
    job.subTotal > 0 &&
    job.subCompleted !== null &&
    job.subCompleted !== undefined
  ) {
    if (job.phase === "staging_updates") {
      detailParts.push(
        t("central.updateCenter.progress.subFiles", {
          completed: job.subCompleted,
          total: job.subTotal,
        }),
      );
    } else if (job.phase === "downloading_snapshots") {
      detailParts.push(
        t("central.updateCenter.progress.subRepos", {
          completed: job.subCompleted,
          total: job.subTotal,
        }),
      );
    } else if (job.phase === "refreshing_copies") {
      detailParts.push(
        t("central.updateCenter.progress.subCopies", {
          total: job.subTotal,
        }),
      );
    }
  }
  const detailText = detailParts.join(" · ");
  const countText = determinate
    ? t("central.updateCenter.progress.countPercent", {
        completed: isReloading ? job.total : job.completed,
        total: job.total,
        percent,
      })
    : null;
  const ariaLabel = determinate
    ? t("central.updateCenter.progress.aria", {
        phase: headline,
        completed: isReloading ? job.total : job.completed,
        total: job.total,
      })
    : headline;

  return (
    <div
      className="space-y-2 rounded-inner border border-border bg-accent px-4 py-3"
      data-testid="update-center-progress-panel"
    >
      <div className="flex items-center justify-between gap-3 text-sm">
        <span
          className="flex min-w-0 items-center gap-2 font-medium text-foreground"
          aria-live="polite"
          data-testid="update-center-progress-headline"
        >
          <Loader2
            className="size-3.5 shrink-0 animate-spin text-primary-text"
            aria-hidden="true"
          />
          <span className="truncate">{headline}</span>
        </span>
        {countText ? (
          <span
            className="shrink-0 text-xs tabular-nums text-muted-foreground"
            data-testid="update-center-progress-count"
          >
            {countText}
          </span>
        ) : null}
      </div>

      {detailText ? (
        <div
          className="truncate text-xs text-muted-foreground"
          title={detailText}
          data-testid="update-center-progress-detail"
        >
          {detailText}
        </div>
      ) : null}

      <div
        className="h-2 overflow-hidden rounded-full bg-popover"
        role="progressbar"
        aria-label={ariaLabel}
        aria-valuemin={0}
        aria-valuemax={determinate ? job.total : undefined}
        aria-valuenow={
          determinate ? (isReloading ? job.total : job.completed) : undefined
        }
        aria-valuetext={countText ? `${headline} ${countText}` : headline}
      >
        <div
          className={cn(
            "h-full rounded-full bg-primary",
            determinate
              ? "transition-[width] duration-200 ease-out"
              : "w-1/3 animate-pulse",
          )}
          style={determinate ? { width: `${percent}%` } : undefined}
        />
      </div>

      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs tabular-nums text-muted-foreground">
        <span>
          {t("central.updateCenter.progress.succeeded", {
            count: job.succeeded,
          })}
        </span>
        {job.skipped > 0 ? (
          <span>
            {t("central.updateCenter.progress.skipped", { count: job.skipped })}
          </span>
        ) : null}
        <span
          className={cn(
            job.failed > 0 &&
              "rounded-full bg-destructive-tint px-1.5 text-destructive-text",
          )}
        >
          {t("central.updateCenter.progress.failed", { count: job.failed })}
        </span>
      </div>
    </div>
  );
}

function ActiveRefreshPanel({
  progress,
  isRetrying,
}: {
  progress: SkillUpdateInventoryRefreshProgress;
  isRetrying: boolean;
}) {
  const { t } = useTranslation();
  const determinate = progress.total > 0;
  const percent = determinate
    ? Math.min(100, Math.round((progress.completed / progress.total) * 100))
    : 0;
  const headline =
    progress.phase === "finalizing"
      ? t("central.updateCheckMode.progress.finalizing")
      : determinate
        ? isRetrying
          ? t("central.updateCenter.progress.retryingRepos", {
              completed: progress.completed,
              total: progress.total,
            })
          : t("central.updateCheckMode.progress.checking", {
              completed: progress.completed,
              total: progress.total,
            })
        : t("central.updateCheckMode.progress.preparing");

  const ariaLabel = determinate
    ? t("central.updateCheckMode.progress.aria", {
        completed: progress.completed,
        total: progress.total,
      })
    : t("central.updateCheckMode.progress.ariaPreparing");

  return (
    <div
      className="space-y-2 rounded-inner border border-border bg-accent px-4 py-3"
      data-testid="update-center-refresh-progress-panel"
    >
      <div className="flex items-center justify-between gap-3 text-sm">
        <span
          className="flex min-w-0 items-center gap-2 font-medium text-foreground"
          aria-live="polite"
        >
          <Loader2
            className="size-3.5 shrink-0 animate-spin text-primary-text"
            aria-hidden="true"
          />
          <span className="truncate">{headline}</span>
        </span>
        {determinate ? (
          <span className="shrink-0 text-xs tabular-nums text-muted-foreground">
            {percent}%
          </span>
        ) : null}
      </div>

      <div
        className="h-2 overflow-hidden rounded-full bg-popover"
        role="progressbar"
        aria-label={ariaLabel}
        aria-valuemin={0}
        aria-valuemax={determinate ? progress.total : undefined}
        aria-valuenow={determinate ? progress.completed : undefined}
      >
        <div
          className={cn(
            "h-full rounded-full bg-primary",
            determinate
              ? "transition-[width] duration-200 ease-out"
              : "w-1/3 animate-pulse",
          )}
          style={determinate ? { width: `${percent}%` } : undefined}
        />
      </div>

      {progress.phase === "checking" && progress.activeRepositories.length > 0 ? (
        <ul
          className="flex flex-wrap gap-1.5"
          aria-label={t("central.updateCheckMode.progress.activeRepositories")}
        >
          {progress.activeRepositories.map((repo) => (
            <li
              key={repo.key}
              className="inline-flex max-w-full items-center gap-1.5 rounded-control bg-popover px-2 py-0.5 text-xs text-muted-foreground"
              title={repo.name}
            >
              <LoaderCircle
                className="size-3 shrink-0 animate-spin text-primary-text"
                aria-hidden="true"
              />
              <span className="truncate">{repo.name}</span>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

function ExecutionResultBanner({
  result,
  onDismiss,
}: {
  result: UpdateCenterExecutionSummary;
  onDismiss: () => void;
}) {
  const { t } = useTranslation();
  const isDestructive = result.status === "failed";

  const summaryText =
    result.status === "cancelled"
      ? t("central.updateCenter.progress.resultCancelled", {
          succeeded: result.succeeded,
          failed: result.failed,
        })
      : result.status === "partial"
        ? t("central.updateCenter.progress.resultPartial", {
            succeeded: result.succeeded,
            failed: result.failed,
          })
        : t("central.updateCenter.progress.resultFailed", {
            failed: result.failed,
          });

  function formatFailure(item: UpdateCenterFailureSummaryItem): string {
    const message = item.errorCode
      ? formatBackendError(
          {
            code: item.errorCode,
            message: t("backendErrors.central_updates.item_failed"),
            retryable: false,
          },
          t,
        )
      : item.error
        ? formatBackendError(item.error, t)
        : t("backendErrors.central_updates.item_failed");
    return `${item.identifier}: ${message}`;
  }

  return (
    <div
      className={cn(
        "space-y-2 rounded-inner border px-4 py-3 text-xs",
        isDestructive
          ? "border-destructive/30 bg-destructive-tint text-destructive-text"
          : "border-warning/30 bg-warning-tint text-warning-foreground",
      )}
      role="status"
      data-testid="update-center-result-banner"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-start gap-2">
          <AlertTriangle
            className="mt-0.5 size-4 shrink-0"
            aria-hidden="true"
          />
          <div className="min-w-0 space-y-0.5">
            <p className="font-medium">{summaryText}</p>
            {result.error ? (
              <p className="text-xs opacity-90">
                {formatBackendError(result.error, t)}
              </p>
            ) : null}
          </div>
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          onClick={onDismiss}
          aria-label={t("central.updateCenter.progress.dismissResult")}
          data-testid="update-center-dismiss-result"
        >
          <XIcon className="size-3.5" aria-hidden="true" />
        </Button>
      </div>

      {result.failures.length > 0 ? (
        <details
          className="text-xs"
          open={result.failures.length <= 3}
          data-testid="update-center-result-failures"
        >
          <summary className="cursor-pointer font-medium">
            {t("central.updateCenter.progress.viewFailures", {
              count: result.failures.length,
            })}
          </summary>
          <ul className="scrollbar-subtle mt-1.5 max-h-32 space-y-1 overflow-y-auto pl-4 list-disc">
            {result.failures.map((failure, index) => (
              <li
                key={`${index}:${failure.identifier}:${failure.step ?? ""}`}
                className="break-words"
              >
                {formatFailure(failure)}
              </li>
            ))}
          </ul>
        </details>
      ) : null}
    </div>
  );
}
