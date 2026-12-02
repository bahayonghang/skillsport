import {
  CheckCircle2,
  Globe2,
  Palette,
  SlidersHorizontal,
  Type,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { FontFamilyPicker } from "@/components/ui/font-family-picker";
import { WindowMaterialSetting } from "@/components/settings/WindowMaterialSetting";
import {
  DEFAULT_FONT_PREFERENCES,
  FALLBACK_FONT_OPTIONS,
  FONT_SCALE_OPTIONS,
  UI_FONT_OPTIONS,
  loadFontPreferences,
  resolveUiFontFamily,
  saveFallbackFont,
  saveFontScale,
  saveUiFont,
  type FallbackFontKey,
  type FontPreferences,
  type UiFontKey,
} from "@/lib/displayFont";
import { cn } from "@/lib/utils";
import {
  fontThemeModeForFlavor,
  THEME_FLAVORS,
  type ThemeFlavor,
} from "@/stores/themeStore";

interface AppearanceSettingsSectionProps {
  flavor: ThemeFlavor;
  onSetFlavor: (flavor: ThemeFlavor) => void;
}

export function AppearanceSettingsSection({
  flavor,
  onSetFlavor,
}: AppearanceSettingsSectionProps) {
  const { t, i18n } = useTranslation();
  const [prefs, setPrefs] = useState<FontPreferences>(DEFAULT_FONT_PREFERENCES);
  const currentLanguage = getCurrentLanguage(i18n.language);
  const legacySourceMode = fontThemeModeForFlavor(flavor);

  useEffect(() => {
    let cancelled = false;
    void loadFontPreferences(legacySourceMode).then((loaded) => {
      if (cancelled) return;
      setPrefs((current) =>
        fontPreferencesEqual(current, loaded) ? current : loaded,
      );
    });
    return () => {
      cancelled = true;
    };
    // Initial hydration only; switching theme does not swap global UI font.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function handleUiFontChoice(key: UiFontKey, custom: string) {
    setPrefs((current) => ({ ...current, font: key, fontCustom: custom }));
    await saveUiFont(key, custom);
  }

  async function handleFallbackChoice(key: FallbackFontKey, custom: string) {
    setPrefs((current) => ({
      ...current,
      fallback: key,
      fallbackCustom: custom,
    }));
    await saveFallbackFont(key, custom);
  }

  async function handleScale(value: number) {
    setPrefs((current) => ({ ...current, scale: value }));
    await saveFontScale(value);
  }

  return (
    <div className="space-y-4" data-settings-section="appearance">
      <SettingGroup
        icon={Palette}
        title={t("settings.appearance.themeGroup")}
        description={t("settings.appearance.themeGroupDesc")}
      >
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-[minmax(0,3fr)_minmax(18rem,2fr)] lg:items-start">
          <ControlField label={t("settings.appearance.themeMode")}>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {THEME_FLAVORS.map((item) => (
                <ThemePreviewCard
                  key={item}
                  flavor={item}
                  selected={item === flavor}
                  onSelect={() => onSetFlavor(item)}
                />
              ))}
            </div>
          </ControlField>
          <WindowMaterialSetting />
        </div>
      </SettingGroup>

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <SettingGroup
          icon={Globe2}
          title={t("settings.appearance.languageGroup")}
          description={t("settings.appearance.languageGroupDesc")}
        >
          <SegmentedControl
            options={[
              { value: "zh", label: t("settings.chinese") },
              { value: "en", label: t("settings.english") },
            ]}
            value={currentLanguage}
            onChange={(value) => void i18n.changeLanguage(value)}
          />
        </SettingGroup>

        <SettingGroup
          icon={SlidersHorizontal}
          title={t("settings.appearance.densityGroup")}
          description={t("settings.appearance.densityGroupDesc")}
        >
          <div className="space-y-4">
            <SegmentedControl
              options={FONT_SCALE_OPTIONS.map((option) => ({
                value: String(option.value),
                label: t(`settings.appearance.${option.labelKey}`),
              }))}
              value={String(prefs.scale)}
              onChange={(value) => void handleScale(Number(value))}
            />
            <div className="flex min-h-14 items-center justify-between gap-4 rounded-inner bg-accent px-4 py-3">
              <span className="font-display text-base font-semibold tabular-nums">
                {t("settings.appearance.scaleSpecimen")}
              </span>
              <span className="text-sm tabular-nums text-muted-foreground">
                {Math.round(prefs.scale * 100)}%
              </span>
            </div>
          </div>
        </SettingGroup>
      </div>

      <SettingGroup
        icon={Type}
        title={t("settings.appearance.typographyGroup")}
        description={t("settings.appearance.typographyGroupDesc")}
      >
        <div
          className="space-y-4"
          role="group"
          aria-label={t("settings.appearance.typographyOptionsLabel")}
        >
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="block min-w-0 space-y-1.5">
              <span className="text-xs text-muted-foreground">
                {t("settings.appearance.uiFont")}
              </span>
              <FontFamilyPicker
                ariaLabel={t("settings.appearance.uiFont")}
                presetNamespace="uiFontOption"
                presets={UI_FONT_OPTIONS}
                valueKey={prefs.font}
                customFamily={prefs.fontCustom}
                className="h-10 min-h-[40px]"
                onChange={(key, custom) =>
                  void handleUiFontChoice(key as UiFontKey, custom)
                }
              />
            </div>
            <div className="block min-w-0 space-y-1.5">
              <span className="text-xs text-muted-foreground">
                {t("settings.appearance.fallbackFont")}
              </span>
              <FontFamilyPicker
                ariaLabel={t("settings.appearance.fallbackFont")}
                presetNamespace="fallbackFontOption"
                presets={FALLBACK_FONT_OPTIONS}
                valueKey={prefs.fallback}
                customFamily={prefs.fallbackCustom}
                className="h-10 min-h-[40px]"
                onChange={(key, custom) =>
                  void handleFallbackChoice(key as FallbackFontKey, custom)
                }
              />
            </div>
          </div>

          <div
            className="min-h-14 rounded-inner bg-accent px-4 py-3"
            style={{ fontFamily: resolveUiFontFamily(prefs) }}
          >
            <div className="text-base font-semibold">
              {t("settings.appearance.mixedSpecimen")}
            </div>
            <div className="mt-1 text-xs text-muted-foreground">Aa 0123</div>
          </div>
        </div>
      </SettingGroup>
    </div>
  );
}

/**
 * Theme choice as a preview card (DESIGN.md Settings · Appearance): a
 * miniature canvas with a sidebar and two panels painted from the target
 * theme's own tokens (the preview subtree carries that `data-theme`, so the
 * swatch is right whichever theme is active). No real blur. Selected = mint
 * stroke + check icon + `aria-pressed`; the accessible name is the theme
 * label only, the description is wired through `aria-describedby`.
 */
function ThemePreviewCard({
  flavor,
  selected,
  onSelect,
}: {
  flavor: ThemeFlavor;
  selected: boolean;
  onSelect: () => void;
}) {
  const { t } = useTranslation();
  const labelId = useId();
  const descriptionId = useId();

  return (
    <button
      type="button"
      aria-pressed={selected}
      aria-labelledby={labelId}
      aria-describedby={descriptionId}
      data-theme-preview={flavor}
      onClick={onSelect}
      className={cn(
        "focus-ring group flex min-h-[40px] min-w-0 flex-col gap-3 rounded-inner border p-2 text-left transition-[border-color,background-color,transform] duration-150 active:translate-y-px motion-reduce:transition-none motion-reduce:active:translate-y-0",
        selected
          ? "tint-primary border-primary-stroke"
          : "border-border hover:bg-accent",
      )}
    >
      <span
        aria-hidden="true"
        data-theme={flavor}
        className="relative block h-24 overflow-hidden rounded-control bg-(--background) bg-[radial-gradient(10rem_6rem_at_10%_0%,var(--canvas-blob-1),transparent_70%),radial-gradient(10rem_6rem_at_95%_100%,var(--canvas-blob-2),transparent_70%),linear-gradient(135deg,var(--canvas-from),var(--canvas-to))]"
      >
        <span className="absolute inset-y-2 left-2 flex w-1/4 flex-col gap-1.5 rounded-control border border-glass-stroke bg-sidebar p-1.5">
          <span className="h-2 w-full rounded-full border border-primary-stroke bg-primary-tint" />
          <span className="h-1.5 w-3/4 rounded-full bg-muted-foreground/30" />
          <span className="h-1.5 w-2/3 rounded-full bg-muted-foreground/30" />
        </span>
        <span className="absolute top-2 right-2 left-[calc(25%+1rem)] flex h-9 items-center gap-1.5 rounded-control border border-glass-stroke bg-card px-2">
          <span className="h-1.5 w-1/3 rounded-full bg-foreground/70" />
          <span className="ml-auto h-3 w-6 rounded-full bg-primary" />
        </span>
        <span className="absolute right-2 bottom-2 left-[calc(25%+1rem)] grid h-9 grid-cols-2 gap-1.5">
          <span className="rounded-control bg-card tint-primary" />
          <span className="rounded-control bg-card tint-secondary" />
        </span>
      </span>
      <span className="flex min-w-0 items-start justify-between gap-2 px-1 pb-1">
        <span className="min-w-0">
          <span
            id={labelId}
            className={cn(
              "block text-sm font-medium",
              selected ? "text-primary-text" : "text-foreground",
            )}
          >
            {t(`settings.appearance.themeOption.${flavor}`)}
          </span>
          <span
            id={descriptionId}
            className="mt-0.5 block text-xs text-muted-foreground"
          >
            {t(`settings.appearance.themeOptionDesc.${flavor}`)}
          </span>
        </span>
        {selected ? (
          <CheckCircle2
            className="mt-0.5 size-4 shrink-0 text-primary-text"
            aria-hidden="true"
          />
        ) : null}
      </span>
    </button>
  );
}

function SettingGroup({
  icon: Icon,
  title,
  description,
  children,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  children: React.ReactNode;
}) {
  const headingId = useId();

  return (
    <section
      aria-labelledby={headingId}
      className="glass-panel flex flex-col rounded-card px-5 py-4"
    >
      <div className="flex min-w-0 items-start gap-2.5">
        <span
          className="mt-0.5 flex size-5 shrink-0 items-center justify-center text-muted-foreground"
          aria-hidden="true"
        >
          <Icon className="size-4" />
        </span>
        <div className="min-w-0">
          <h2
            id={headingId}
            className="text-balance font-heading text-base font-semibold leading-6"
          >
            {title}
          </h2>
          <p className="mt-0.5 max-w-3xl text-pretty text-sm leading-6 text-muted-foreground">
            {description}
          </p>
        </div>
      </div>
      <div className="mt-5 min-w-0">{children}</div>
    </section>
  );
}

function ControlField({
  label,
  children,
}: {
  label: string;
  children: React.ReactNode;
}) {
  return (
    <div className="min-w-0 space-y-2">
      <div className="text-sm font-medium text-foreground">{label}</div>
      {children}
    </div>
  );
}

// Segmented pill group (same language as the Usage filter groups): neutral
// `bg-accent` track, selected item = mint tint + 1px mint stroke + mint text.
function SegmentedControl({
  options,
  value,
  onChange,
}: {
  options: readonly { value: string; label: string }[];
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <div className="inline-flex max-w-full flex-wrap gap-0.5 rounded-pill bg-accent p-0.5">
      {options.map((option) => {
        const active = value === option.value;
        return (
          <Button
            key={option.value}
            type="button"
            size="sm"
            variant="ghost"
            aria-pressed={active}
            onClick={() => onChange(option.value)}
            className={cn(
              "h-10 min-h-[40px] px-4 text-sm md:h-10",
              active
                ? "border-primary-stroke bg-primary-tint text-primary-text hover:bg-primary-tint hover:text-primary-text"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            {option.label}
          </Button>
        );
      })}
    </div>
  );
}

function getCurrentLanguage(language: string): "zh" | "en" {
  return language.toLowerCase().startsWith("zh") ? "zh" : "en";
}

function fontPreferencesEqual(left: FontPreferences, right: FontPreferences) {
  return (
    left.font === right.font &&
    left.fontCustom === right.fontCustom &&
    left.fallback === right.fallback &&
    left.fallbackCustom === right.fallbackCustom &&
    Math.abs(left.scale - right.scale) < 1e-6
  );
}
