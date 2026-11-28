import {
  Bot,
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  KeyRound,
  Loader2,
  ServerCog,
  SlidersHorizontal,
  X,
} from "lucide-react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";

import { Badge, type BadgeTone } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SecretValueInput } from "@/components/settings/SecretValueInput";
import { SettingsSection } from "@/components/settings/SettingsSection";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import {
  AI_PROVIDERS,
  API_PROTOCOLS,
  REGION_LABEL_KEYS,
  REGION_LABELS,
  resolveProviderApiKeyUrl,
  type ApiProtocol,
  type RegionId,
} from "@/data/aiProviders";
import { formatBackendError } from "@/lib/backendError";
import { cn } from "@/lib/utils";
import { AI_BROWSER_FIXTURE_TEST_CODE } from "@/stores/settingsStore.aiSlice";
import type {
  AiConnectionTestResult,
  AiSaveStatus,
  AiSettings,
} from "@/stores/settingsStore";
import type { AiApiKeyState, SecretStorageState } from "@/types/credentials";

interface AiSettingsSectionProps {
  aiSaveError: string | null;
  aiSaveStatus: AiSaveStatus;
  aiApiKeyState: AiApiKeyState;
  aiSettings: AiSettings;
  aiTestResult: AiConnectionTestResult | null;
  aiTesting: boolean;
  isLoadingAiSettings: boolean;
  lang: string;
  resolvedUrl: string;
  showAiTestDetails: boolean;
  onProviderChange: (id: string) => void;
  onClearApiKey: () => void;
  onSetShowAiTestDetails: (
    value: boolean | ((current: boolean) => boolean),
  ) => void;
  onTestConnection: () => void;
  onUpdateAiSettings: (patch: Partial<AiSettings>) => void;
}

export function AiSettingsSection({
  aiSaveError,
  aiSaveStatus,
  aiApiKeyState,
  aiSettings,
  aiTestResult,
  aiTesting,
  isLoadingAiSettings,
  lang,
  resolvedUrl,
  showAiTestDetails,
  onProviderChange,
  onClearApiKey,
  onSetShowAiTestDetails,
  onTestConnection,
  onUpdateAiSettings,
}: AiSettingsSectionProps) {
  const { t } = useTranslation();
  const currentProvider = AI_PROVIDERS.find(
    (provider) => provider.id === aiSettings.provider,
  );
  const currentProviderLabel = currentProvider
    ? t(currentProvider.labelKey)
    : aiSettings.provider;
  const providerApiKeyUrl = resolveProviderApiKeyUrl(
    currentProvider,
    aiSettings.region,
  );
  const aiControlsDisabled = isLoadingAiSettings || aiSaveStatus === "saving";

  return (
    <SettingsSection
      sectionId="ai-provider"
      title={t("settings.aiProviderTitle")}
      description={t("settings.aiProviderDesc")}
      icon={<Bot className="size-5 shrink-0 text-muted-foreground" />}
    >
      <div className="space-y-4">
        <div className="rounded-inner bg-accent p-4">
          <div className="mb-3 flex flex-wrap items-start justify-between gap-3">
            <div>
              <h3
                id="settings-ai-provider-label"
                className="text-xs font-medium text-foreground"
              >
                {t("settings.aiProviderLabel")}
              </h3>
              <p className="mt-1 text-xs text-muted-foreground">
                {t("settings.aiProviderConsoleHint")}
              </p>
            </div>
            <Badge tone={secretStorageTone(aiApiKeyState.storageState)}>
              {aiApiKeyState.configured ||
              aiApiKeyState.storageState === "unreadable"
                ? t(
                    `settings.aiApiKeyStorageState.${aiApiKeyState.storageState}`,
                  )
                : t("settings.aiApiKeyNotConfigured")}
            </Badge>
          </div>
          <div
            className="flex flex-wrap gap-2"
            role="group"
            aria-labelledby="settings-ai-provider-label"
          >
            {AI_PROVIDERS.map((provider) => (
              <button
                key={provider.id}
                type="button"
                onClick={() => onProviderChange(provider.id)}
                disabled={aiControlsDisabled}
                aria-pressed={aiSettings.provider === provider.id}
                className={cn(
                  "focus-ring inline-flex min-h-[40px] cursor-pointer items-center justify-center rounded-pill border px-3.5 py-2 text-xs transition-[background-color,color,border-color] duration-150 motion-reduce:transition-none disabled:cursor-not-allowed disabled:opacity-50",
                  aiSettings.provider === provider.id
                    ? "tint-primary border-primary-stroke font-medium text-primary-text"
                    : "border-glass-stroke bg-input-surface text-muted-foreground hover:bg-accent hover:text-foreground",
                )}
              >
                {t(provider.labelKey)}
              </button>
            ))}
          </div>
        </div>

        <div className="space-y-3">
          <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
            <div className="flex min-w-0 flex-col rounded-inner bg-accent p-4">
              <h3 className="mb-3 flex items-center gap-2 text-xs font-medium text-muted-foreground">
                <KeyRound className="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t("settings.aiSecretConsoleTitle")}</span>
              </h3>
              <SecretValueInput
                id="settings-ai-api-key"
                label={t("settings.aiApiKeyLabel")}
                labelAction={
                  providerApiKeyUrl ? (
                    <a
                      href={providerApiKeyUrl}
                      target="_blank"
                      rel="noreferrer"
                      className="focus-ring inline-flex items-center gap-1 rounded-control text-xs font-medium text-primary-text hover:underline"
                      aria-label={t("settings.aiApiKeyGetLinkAria", {
                        provider: currentProviderLabel,
                      })}
                    >
                      <span>{t("settings.aiApiKeyGetLink")}</span>
                      <ExternalLink className="size-3" aria-hidden="true" />
                    </a>
                  ) : null
                }
                value={aiSettings.apiKey}
                configured={aiApiKeyState.configured}
                disabled={aiControlsDisabled}
                placeholder={t("settings.aiApiKeyPlaceholder")}
                savedHiddenHint={t("settings.aiApiKeyConfiguredNoReveal", {
                  provider: currentProviderLabel,
                })}
                inputReplacementHint={t("settings.aiApiKeyWillReplace", {
                  provider: currentProviderLabel,
                })}
                onChange={(nextValue) =>
                  onUpdateAiSettings({ apiKey: nextValue })
                }
              />
              <div className="mt-3 space-y-2 text-xs text-muted-foreground">
                <p>
                  {t("settings.aiApiKeyActiveState", {
                    provider: currentProviderLabel,
                    state: getAiApiKeyActiveStateLabel(t, aiApiKeyState),
                  })}
                </p>
                {aiApiKeyState.configured && aiApiKeyState.fingerprint ? (
                  <p>
                    {t("settings.aiApiKeyFingerprint", {
                      fingerprint: aiApiKeyState.fingerprint,
                    })}
                  </p>
                ) : null}
                {aiApiKeyState.error ? (
                  <p className="text-warning-foreground">
                    {t("settings.aiApiKeyMigrationWarning")}
                  </p>
                ) : null}
              </div>
              <Button
                variant="glass"
                size="sm"
                className="mt-3 self-start"
                disabled={aiControlsDisabled || !aiApiKeyState.configured}
                onClick={onClearApiKey}
              >
                {t("settings.aiApiKeyClear")}
              </Button>
            </div>

            <div className="flex min-w-0 flex-col rounded-inner bg-accent p-4">
              <h3 className="mb-3 flex items-center gap-2 text-xs font-medium text-muted-foreground">
                <ServerCog className="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t("settings.aiRuntimeConsoleTitle")}</span>
              </h3>
              <div className="space-y-3">
                {currentProvider && currentProvider.regions.length > 1 ? (
                  <AiRegionPicker
                    lang={lang}
                    region={aiSettings.region}
                    regions={currentProvider.regions}
                    disabled={aiControlsDisabled}
                    onChange={(region) => onUpdateAiSettings({ region })}
                  />
                ) : null}
                <div>
                  <label
                    htmlFor="settings-ai-model"
                    className="mb-1 block text-xs text-muted-foreground"
                  >
                    {t("settings.aiModelLabel")}
                  </label>
                  <Input
                    id="settings-ai-model"
                    placeholder={t("settings.aiModelPlaceholder")}
                    value={aiSettings.model}
                    disabled={aiControlsDisabled}
                    onChange={(event) =>
                      onUpdateAiSettings({ model: event.target.value })
                    }
                  />
                </div>
                {aiSettings.provider === "custom" && (
                  <div className="space-y-3">
                    <div>
                      <label
                        htmlFor="settings-ai-api-url"
                        className="mb-1 block text-xs text-muted-foreground"
                      >
                        {t("settings.aiApiUrlLabel")}
                      </label>
                      <Input
                        id="settings-ai-api-url"
                        placeholder={t("settings.aiApiUrlPlaceholder")}
                        value={aiSettings.customUrl}
                        disabled={aiControlsDisabled}
                        onChange={(event) =>
                          onUpdateAiSettings({ customUrl: event.target.value })
                        }
                      />
                    </div>
                    <AiProtocolPicker
                      protocol={aiSettings.protocol}
                      disabled={aiControlsDisabled}
                      onChange={(protocol) => onUpdateAiSettings({ protocol })}
                    />
                  </div>
                )}
              </div>
            </div>
          </div>
          <AiSaveStatusRow
            aiSaveError={aiSaveError}
            aiSaveStatus={aiSaveStatus}
            isLoadingAiSettings={isLoadingAiSettings}
          />
        </div>

        <div className="rounded-inner bg-accent p-4">
          <h3 className="mb-3 flex items-center gap-2 text-xs font-medium text-muted-foreground">
            <SlidersHorizontal className="size-3.5 shrink-0" aria-hidden="true" />
            <span>{t("settings.aiControlsConsoleTitle")}</span>
          </h3>
          <AiTagRateSettings
            aiSettings={aiSettings}
            onUpdateAiSettings={onUpdateAiSettings}
          />
        </div>
        <div className="flex flex-wrap items-center gap-3">
          {resolvedUrl && (
            <div
              className="min-w-0 flex-1 truncate rounded-control bg-input-surface px-3 py-2 font-mono text-ui-meta text-muted-foreground"
              title={resolvedUrl}
            >
              {resolvedUrl}
            </div>
          )}
          <Button
            variant="glass"
            size="sm"
            disabled={
              aiControlsDisabled ||
              aiTesting ||
              (!aiSettings.apiKey && !aiApiKeyState.configured) ||
              !resolvedUrl
            }
            onClick={onTestConnection}
            className="min-h-[40px] shrink-0"
          >
            {aiTesting ? (
              <Loader2 className="size-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Bot className="size-3.5" aria-hidden="true" />
            )}
            <span>{t("settings.aiTestConnection")}</span>
          </Button>
        </div>
        {aiTestResult && currentProvider && (
          <AiTestResultPanel
            aiRegion={aiSettings.region}
            aiTestResult={aiTestResult}
            currentProviderRegionCount={currentProvider.regions.length}
            lang={lang}
            providerLabel={t(currentProvider.labelKey)}
            showAiTestDetails={showAiTestDetails}
            onSetShowAiTestDetails={onSetShowAiTestDetails}
          />
        )}
      </div>
    </SettingsSection>
  );
}

function secretStorageTone(state: SecretStorageState): BadgeTone {
  switch (state) {
    case "stored":
      return "success";
    case "session":
      return "warning";
    case "unreadable":
      return "destructive";
    case "missing":
    default:
      return "neutral";
  }
}

function getAiApiKeyActiveStateLabel(
  t: TFunction,
  aiApiKeyState: AiApiKeyState,
) {
  if (aiApiKeyState.storageState === "unreadable") {
    return t("settings.aiApiKeyActiveUnavailable");
  }
  return aiApiKeyState.configured
    ? t("settings.aiApiKeyActiveConfigured")
    : t("settings.aiApiKeyActiveMissing");
}

interface AiRegionPickerProps {
  lang: string;
  region: RegionId;
  regions: RegionId[];
  disabled?: boolean;
  onChange: (region: RegionId) => void;
}

function AiRegionPicker({
  lang: _lang,
  region,
  regions,
  disabled = false,
  onChange,
}: AiRegionPickerProps) {
  const { t } = useTranslation();

  return (
    <div>
      <div
        id="settings-ai-region-label"
        className="text-xs text-muted-foreground mb-2"
      >
        {t("settings.aiRegionLabel")}
      </div>
      <div
        className="flex flex-wrap gap-2"
        role="group"
        aria-labelledby="settings-ai-region-label"
      >
        {regions.map((item) => (
          <button
            key={item}
            type="button"
            onClick={() => onChange(item)}
            disabled={disabled}
            aria-pressed={region === item}
            className={cn(
              "focus-ring inline-flex min-h-[40px] cursor-pointer items-center justify-center rounded-pill border px-3.5 py-2 text-xs transition-[background-color,color,border-color] duration-150 motion-reduce:transition-none disabled:cursor-not-allowed disabled:opacity-50",
              region === item
                ? "tint-primary border-primary-stroke font-medium text-primary-text"
                : "border-glass-stroke bg-input-surface text-muted-foreground hover:bg-accent hover:text-foreground",
            )}
          >
            {t(REGION_LABEL_KEYS[item])}
          </button>
        ))}
      </div>
    </div>
  );
}

interface AiProtocolPickerProps {
  protocol: ApiProtocol;
  disabled?: boolean;
  onChange: (protocol: ApiProtocol) => void;
}

function AiProtocolPicker({
  protocol,
  disabled = false,
  onChange,
}: AiProtocolPickerProps) {
  const { t } = useTranslation();

  return (
    <div>
      <div
        id="settings-ai-protocol-label"
        className="mb-2 text-xs text-muted-foreground"
      >
        {t("settings.aiProtocolLabel")}
      </div>
      <div
        className="grid gap-2 sm:grid-cols-3"
        role="radiogroup"
        aria-labelledby="settings-ai-protocol-label"
      >
        {API_PROTOCOLS.map((item) => (
          <button
            key={item.id || "auto"}
            type="button"
            role="radio"
            disabled={disabled}
            aria-checked={protocol === item.id}
            onClick={() => onChange(item.id)}
            className={cn(
              "focus-ring min-h-[40px] min-w-0 cursor-pointer rounded-control border px-3 py-2 text-left text-xs transition-[background-color,color,border-color] duration-150 motion-reduce:transition-none disabled:cursor-not-allowed disabled:opacity-50",
              protocol === item.id
                ? "tint-primary border-primary-stroke text-primary-text"
                : "border-glass-stroke bg-input-surface text-muted-foreground hover:bg-accent hover:text-foreground",
            )}
          >
            <span className="block font-medium">{t(item.labelKey)}</span>
            <span className="mt-1 block text-ui-meta text-muted-foreground">
              {t(item.descriptionKey)}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}

interface AiSaveStatusRowProps {
  aiSaveError: string | null;
  aiSaveStatus: AiSaveStatus;
  isLoadingAiSettings: boolean;
}

function AiSaveStatusRow({
  aiSaveError,
  aiSaveStatus,
  isLoadingAiSettings,
}: AiSaveStatusRowProps) {
  const { t } = useTranslation();

  return (
    <div className="flex items-center gap-2 text-xs" role="status">
      {aiSaveStatus === "saving" || isLoadingAiSettings ? (
        <>
          <Loader2 className="size-3 animate-spin text-muted-foreground" />
          <span className="text-muted-foreground">
            {t("settings.aiSaveSaving")}
          </span>
        </>
      ) : aiSaveStatus === "saved" ? (
        <span className="text-success-foreground">
          {t("settings.aiSaveSaved")}
        </span>
      ) : aiSaveStatus === "error" ? (
        <span className="text-destructive-text">
          {t("settings.aiSaveError", { error: aiSaveError ?? "" })}
        </span>
      ) : null}
    </div>
  );
}

interface AiTagRateSettingsProps {
  aiSettings: AiSettings;
  onUpdateAiSettings: (patch: Partial<AiSettings>) => void;
}

function AiTagRateSettings({
  aiSettings,
  onUpdateAiSettings,
}: AiTagRateSettingsProps) {
  const { t } = useTranslation();

  return (
    <div className="grid grid-cols-1 gap-4 xl:grid-cols-2 xl:items-start">
      <div className="flex flex-wrap items-start justify-between gap-3 rounded-control bg-input-surface p-3">
        <div className="min-w-0 flex-1">
          <div
            id="settings-ai-tag-rate-title"
            className="text-sm font-medium text-foreground"
          >
            {t("settings.aiTagRateTitle")}
          </div>
          <p className="mt-1 text-xs leading-5 text-muted-foreground">
            {t("settings.aiTagRateDesc")}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <span
            id="settings-ai-tag-stop-on-rate-limit-label"
            className="text-xs text-muted-foreground"
          >
            {t("settings.aiTagStopOn429Label")}
          </span>
          <Switch
            checked={aiSettings.tagStopOnRateLimit}
            onCheckedChange={(checked) =>
              onUpdateAiSettings({ tagStopOnRateLimit: checked })
            }
            aria-labelledby="settings-ai-tag-stop-on-rate-limit-label"
          />
        </div>
      </div>
      <div className="grid gap-3 sm:grid-cols-2">
        <div>
          <label
            htmlFor="settings-ai-tag-concurrency"
            className="mb-1 block text-xs text-muted-foreground"
          >
            {t("settings.aiTagConcurrencyLabel")}
          </label>
          <Input
            id="settings-ai-tag-concurrency"
            type="number"
            min={1}
            max={8}
            value={aiSettings.tagConcurrency}
            onChange={(event) =>
              onUpdateAiSettings({ tagConcurrency: event.target.value })
            }
          />
        </div>
        <div>
          <label
            htmlFor="settings-ai-tag-interval"
            className="mb-1 block text-xs text-muted-foreground"
          >
            {t("settings.aiTagIntervalLabel")}
          </label>
          <Input
            id="settings-ai-tag-interval"
            type="number"
            min={0}
            max={60000}
            step={500}
            value={aiSettings.tagIntervalMs}
            onChange={(event) =>
              onUpdateAiSettings({ tagIntervalMs: event.target.value })
            }
          />
        </div>
      </div>
    </div>
  );
}

interface AiTestResultPanelProps {
  aiRegion: RegionId;
  aiTestResult: AiConnectionTestResult;
  currentProviderRegionCount: number;
  lang: string;
  providerLabel: string;
  showAiTestDetails: boolean;
  onSetShowAiTestDetails: (
    value: boolean | ((current: boolean) => boolean),
  ) => void;
}

function resolveAiTestMessage(
  result: AiConnectionTestResult,
  providerLabel: string,
  t: TFunction,
): string {
  if (result.ok) {
    return t("settings.aiTestSuccess", { provider: providerLabel });
  }
  if (result.code === AI_BROWSER_FIXTURE_TEST_CODE) {
    return t("settings.aiTestBrowserUnavailable");
  }
  if (result.code) {
    return formatBackendError(`${result.code}:${result.msg}`, t);
  }
  return result.msg;
}

function AiTestResultPanel({
  aiRegion,
  aiTestResult,
  currentProviderRegionCount,
  lang,
  providerLabel,
  showAiTestDetails,
  onSetShowAiTestDetails,
}: AiTestResultPanelProps) {
  const { t } = useTranslation();
  const message = resolveAiTestMessage(aiTestResult, providerLabel, t);

  return (
    <div
      className={cn(
        "space-y-1.5 rounded-control px-3 py-2 text-xs",
        aiTestResult.ok
          ? "bg-primary-tint text-success-foreground"
          : "bg-destructive-tint text-destructive-text",
      )}
    >
      <p className="flex items-start gap-1.5">
        {aiTestResult.ok ? (
          <Check className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        ) : (
          <X className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        )}
        <span>{message}</span>
      </p>
      {!aiTestResult.ok && aiTestResult.details && (
        <div>
          <button
            type="button"
            className="focus-ring -ml-2 inline-flex min-h-[40px] cursor-pointer items-center gap-1.5 rounded-control px-2 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            onClick={() => onSetShowAiTestDetails((current) => !current)}
            aria-expanded={showAiTestDetails}
          >
            {showAiTestDetails ? (
              <ChevronDown className="size-4 shrink-0" aria-hidden="true" />
            ) : (
              <ChevronRight className="size-4 shrink-0" aria-hidden="true" />
            )}
            <span>{t("settings.aiTestDetails")}</span>
          </button>
          {showAiTestDetails && (
            <pre className="mt-1 max-h-32 overflow-auto whitespace-pre-wrap break-all rounded-control bg-input-surface p-2 font-mono text-ui-meta leading-4 text-muted-foreground">
              {aiTestResult.details}
            </pre>
          )}
        </div>
      )}
      {!aiTestResult.ok && currentProviderRegionCount > 1 && (
        <p className="text-muted-foreground">
          {t("settings.aiTestRegionHint", {
            region:
              lang === "zh"
                ? (REGION_LABELS[aiRegion]?.zh ?? aiRegion)
                : (REGION_LABELS[aiRegion]?.en ?? aiRegion),
          })}
        </p>
      )}
    </div>
  );
}
