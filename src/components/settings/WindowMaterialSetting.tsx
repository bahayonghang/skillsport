import { useId } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { Switch } from "@/components/ui/switch";
import { formatBackendError } from "@/lib/backendError";
import { useWindowMaterialStore } from "@/stores/windowMaterialStore";

/**
 * Windows 11 Mica window material switch rendered inside the Appearance Theme
 * card (or standalone). Reads and updates state exclusively via
 * `useWindowMaterialStore`.
 */
export function WindowMaterialSetting() {
  const { t } = useTranslation();
  const preference = useWindowMaterialStore((state) => state.preference);
  const material = useWindowMaterialStore((state) => state.state);
  const isSaving = useWindowMaterialStore((state) => state.isSaving);
  const setPreference = useWindowMaterialStore((state) => state.setPreference);
  const descriptionId = useId();

  const unsupported = material !== null && !material.supported;
  const unavailableReason =
    material?.reason === "unsupportedOs" ||
    material?.reason === "unsupportedPlatform" ||
    material?.reason === "applyFailed"
      ? material.reason
      : null;
  const checked = !unsupported && preference === "mica";

  async function handleChange(next: boolean) {
    try {
      await setPreference(next ? "mica" : "off");
    } catch (error) {
      toast.error(t("settings.appearance.windowMaterialSaveFailed"), {
        description: formatBackendError(error, t),
      });
    }
  }

  return (
    <div
      className="min-w-0 space-y-2"
      data-testid="window-material-setting"
    >
      <div className="text-sm font-medium text-foreground">
        {t("settings.appearance.windowMaterial")}
      </div>
      <div className="flex min-h-[40px] items-center justify-between gap-4 rounded-inner bg-accent px-4 py-3.5">
        <p
          id={descriptionId}
          className="min-w-0 text-pretty text-xs leading-5 text-muted-foreground"
        >
          {unavailableReason
            ? t(`settings.appearance.windowMaterialUnavailable.${unavailableReason}`)
            : t("settings.appearance.windowMaterialDesc")}
        </p>
        <div className="flex shrink-0 items-center gap-2.5">
          <span
            className="text-xs font-medium text-muted-foreground"
            aria-hidden="true"
          >
            {checked
              ? t("settings.appearance.windowMaterialOn")
              : t("settings.appearance.windowMaterialOff")}
          </span>
          <span className="flex min-h-[40px] min-w-[40px] shrink-0 items-center justify-center">
            <Switch
              checked={checked}
              disabled={unsupported || isSaving}
              onCheckedChange={(next) => void handleChange(next)}
              aria-label={t("settings.appearance.windowMaterialToggle")}
              aria-describedby={descriptionId}
              className="after:absolute after:left-1/2 after:top-1/2 after:size-10 after:min-h-[40px] after:min-w-[40px] after:-translate-x-1/2 after:-translate-y-1/2 after:content-['']"
            />
          </span>
        </div>
      </div>
    </div>
  );
}
