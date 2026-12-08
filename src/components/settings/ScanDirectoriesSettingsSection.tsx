import {
  ChevronDown,
  ChevronRight,
  FolderOpen,
  Loader2,
  Plus,
  Trash2,
} from "lucide-react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { InlineConfirmAction } from "@/components/ui/inline-confirm-action";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { Switch } from "@/components/ui/switch";
import { formatPathForDisplay } from "@/lib/path";
import type { ScanDirectory } from "@/types";

interface ScanDirectoriesSettingsSectionProps {
  isLoadingScanDirs: boolean;
  removingDir: string | null;
  scanDirError: string | null;
  scanDirectories: ScanDirectory[];
  showBuiltinDirs: boolean;
  onAddDirectory: () => void;
  onRemoveDirectory: (path: string) => void;
  onToggleBuiltinDirs: () => void;
  onToggleDirectory: (path: string, active: boolean) => void;
}

export function ScanDirectoriesSettingsSection({
  isLoadingScanDirs,
  removingDir,
  scanDirError,
  scanDirectories,
  showBuiltinDirs,
  onAddDirectory,
  onRemoveDirectory,
  onToggleBuiltinDirs,
  onToggleDirectory,
}: ScanDirectoriesSettingsSectionProps) {
  const { t } = useTranslation();
  const customDirs = scanDirectories.filter((dir) => !dir.is_builtin);
  const builtinDirs = scanDirectories.filter((dir) => dir.is_builtin);
  const BuiltinChevron = showBuiltinDirs ? ChevronDown : ChevronRight;
  const builtinListId = "settings-builtin-scan-dirs";

  return (
    <SettingsSection
      sectionId="scan-directories"
      title={t("settings.scanDirs")}
      description={t("settings.scanDirsDesc")}
      icon={<FolderOpen className="size-5 shrink-0 text-muted-foreground" />}
      action={
        <Button
          variant="glass"
          size="sm"
          onClick={onAddDirectory}
          aria-label={t("settings.addDirAriaLabel")}
        >
          <Plus className="size-3.5" aria-hidden="true" />
          <span>{t("settings.addDirectory")}</span>
        </Button>
      }
    >
      {scanDirError && (
        <p className="mb-3 text-xs text-destructive-text" role="alert">
          {scanDirError}
        </p>
      )}
      {isLoadingScanDirs ? (
        <div className="flex items-center justify-center gap-2 py-4 text-sm text-muted-foreground">
          <Loader2 className="size-4 animate-spin" aria-hidden="true" />
          <span>{t("settings.loading")}</span>
        </div>
      ) : (
        <div className="space-y-3">
          {customDirs.length > 0 && (
            <div className="overflow-hidden rounded-inner bg-accent">
              {customDirs.map((dir) => (
                <ScanDirectoryRow
                  key={dir.id}
                  dir={dir}
                  onRemove={() => onRemoveDirectory(dir.path)}
                  onToggle={(active) => onToggleDirectory(dir.path, active)}
                  isRemoving={removingDir === dir.path}
                />
              ))}
            </div>
          )}
          {customDirs.length === 0 && (
            <p className="py-2 text-center text-xs text-muted-foreground">
              {t("settings.noDirs")}
            </p>
          )}
          {builtinDirs.length > 0 && (
            <div>
              <button
                type="button"
                onClick={onToggleBuiltinDirs}
                aria-expanded={showBuiltinDirs}
                aria-controls={builtinListId}
                className="focus-ring inline-flex min-h-[40px] cursor-pointer items-center gap-2 rounded-control px-2.5 py-2 text-xs font-medium text-muted-foreground transition-[transform,background-color,color] duration-150 hover:bg-accent hover:text-foreground active:translate-y-px motion-reduce:transition-none motion-reduce:active:translate-y-0"
              >
                <BuiltinChevron
                  className="size-4 shrink-0"
                  aria-hidden="true"
                />
                <span>{t("settings.builtinDir")}</span>
                <Badge size="sm" tone="neutral" className="tabular-nums">
                  {builtinDirs.length}
                </Badge>
              </button>
              {showBuiltinDirs ? (
                <div
                  id={builtinListId}
                  className="mt-2 grid grid-cols-1 gap-2 md:grid-cols-2 xl:grid-cols-3"
                >
                  {builtinDirs.map((dir) => {
                    const displayPath = formatPathForDisplay(dir.path);
                    return (
                      <div
                        key={dir.id}
                        className="flex items-start gap-2.5 rounded-control bg-input-surface px-3 py-2.5 text-xs text-muted-foreground"
                      >
                        <FolderOpen
                          className="mt-0.5 size-4 shrink-0 text-muted-foreground"
                          aria-hidden="true"
                        />
                        <div className="min-w-0 flex-1 space-y-1">
                          <div
                            className="break-all font-mono text-ui-meta leading-5 text-foreground"
                            title={displayPath}
                          >
                            {displayPath}
                          </div>
                          {dir.label ? (
                            <div className="flex flex-wrap items-center gap-1.5">
                              <Badge size="sm" tone="neutral">
                                {dir.label}
                              </Badge>
                            </div>
                          ) : null}
                        </div>
                      </div>
                    );
                  })}
                </div>
              ) : (
                <div id={builtinListId} hidden />
              )}
            </div>
          )}
        </div>
      )}
    </SettingsSection>
  );
}

interface ScanDirectoryRowProps {
  dir: ScanDirectory;
  onRemove: () => void;
  onToggle: (active: boolean) => void;
  isRemoving: boolean;
}

function ScanDirectoryRow({
  dir,
  onRemove,
  onToggle,
  isRemoving,
}: ScanDirectoryRowProps) {
  const { t } = useTranslation();
  const action = dir.is_active ? t("settings.enabled") : t("settings.disabled");

  return (
    <div className="flex items-center gap-3 border-b border-border px-4 py-2.5 last:border-0">
      <FolderOpen
        className="size-4 shrink-0 text-muted-foreground"
        aria-hidden="true"
      />
      <div className="min-w-0 flex-1">
        <div className="break-all font-mono text-sm font-medium">
          {formatPathForDisplay(dir.path)}
        </div>
        {dir.label && (
          <div className="text-xs text-muted-foreground mt-0.5">{dir.label}</div>
        )}
        {dir.is_builtin && (
          <div className="text-xs text-muted-foreground mt-0.5">{t("settings.builtinDir")}</div>
        )}
      </div>
      <div className="flex items-center gap-2 shrink-0">
        {!dir.is_builtin && (
          <div className="flex items-center gap-1.5">
            <span className="text-xs text-muted-foreground">
              {action}
            </span>
            <span className="flex min-h-[40px] min-w-[40px] shrink-0 items-center justify-center">
              <Switch
                checked={dir.is_active}
                onCheckedChange={onToggle}
                aria-label={t("settings.enableDirLabel", { action, path: dir.path })}
                className="after:absolute after:left-1/2 after:top-1/2 after:size-10 after:min-h-[40px] after:min-w-[40px] after:-translate-x-1/2 after:-translate-y-1/2 after:content-['']"
              />
            </span>
          </div>
        )}
        {!dir.is_builtin && (
          <InlineConfirmAction
            onConfirm={onRemove}
            isLoading={isRemoving}
            idleAriaLabel={t("settings.removeDirLabel", { path: dir.path })}
            idleTitle={t("settings.removeDirLabel", { path: dir.path })}
            confirmLabel={t("common.confirmDelete")}
            icon={<Trash2 className="size-3.5" />}
          />
        )}
      </div>
    </div>
  );
}
