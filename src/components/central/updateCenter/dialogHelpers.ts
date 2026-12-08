import type { TFunction } from "i18next";

import { formatBackendError } from "@/lib/backendError";
import type { UpdateCenterTab } from "@/stores/updateCenterStore";
import type { SkillUpdateApplyFailure } from "@/types/skillUpdateInventory";

export const TAB_ORDER: readonly UpdateCenterTab[] = [
  "updatable",
  "added",
  "missing",
  "failed",
  "unsupported",
  "duplicates",
  "deletedPlatformCopies",
  "orphans",
] as const;

export const SETTINGS_INTEGRATIONS_GITHUB_PAT_ROUTE =
  "/settings/integrations#github-pat-section";

export function formatApplyFailure(
  failure: SkillUpdateApplyFailure,
  t: TFunction,
): string {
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
