/**
 * 全局字体偏好管理（v3 单一界面字体 + 可选回退字体）。
 *
 * 界面字体统一驱动 `--font-ui`（进而同步驱动 `--font-display` / `--font-heading`
 * 与 `--font-body` / `--font-sans`），不再区分亮暗主题与标题/正文角色；
 * 等宽代码字体 `--font-mono` 保持独立，字号缩放系数单独持久化。
 *
 * 统一经 `get_setting` / `set_setting` IPC 持久化；浏览器演示态由 settings
 * fixture 供数（get_setting→null 回落默认值，set_setting 静默成功）。
 */
import { invoke } from "@/lib/ipc";
import type { FontThemeMode } from "@/stores/themeStore";

export type UiFontKey =
  | "system"
  | "geist"
  | "inter"
  | "jetbrains"
  | "serif"
  | "custom";

export type FallbackFontKey = "system" | "sourceHanSerif" | "custom";

export interface UiFontOption {
  key: UiFontKey;
  /** i18n key under `settings.appearance.uiFontOption.<key>` */
  labelKey: string;
}

export interface FallbackFontOption {
  key: FallbackFontKey;
  /** i18n key under `settings.appearance.fallbackFontOption.<key>` */
  labelKey: string;
}

export interface FontScaleOption {
  value: number;
  labelKey: string;
}

export const UI_FONT_OPTIONS: readonly UiFontOption[] = [
  { key: "system", labelKey: "system" },
  { key: "geist", labelKey: "geist" },
  { key: "inter", labelKey: "inter" },
  { key: "jetbrains", labelKey: "jetbrains" },
  { key: "serif", labelKey: "serif" },
  { key: "custom", labelKey: "custom" },
];

export const FALLBACK_FONT_OPTIONS: readonly FallbackFontOption[] = [
  { key: "system", labelKey: "system" },
  { key: "sourceHanSerif", labelKey: "sourceHanSerif" },
  { key: "custom", labelKey: "custom" },
];

export const FONT_SCALE_OPTIONS: readonly FontScaleOption[] = [
  { value: 0.875, labelKey: "scaleCompact" },
  { value: 1, labelKey: "scaleNormal" },
  { value: 1.125, labelKey: "scaleSpacious" },
];

export interface UiFontProfile {
  font: UiFontKey;
  fontCustom: string;
  fallback: FallbackFontKey;
  fallbackCustom: string;
}

export interface FontPreferences extends UiFontProfile {
  scale: number;
}

export const DEFAULT_FONT_PROFILE: UiFontProfile = {
  font: "system",
  fontCustom: "",
  fallback: "system",
  fallbackCustom: "",
};

export const DEFAULT_FONT_PREFERENCES: FontPreferences = {
  ...DEFAULT_FONT_PROFILE,
  scale: 1,
};

const V3_STORAGE_KEYS: Record<keyof UiFontProfile, string> = {
  font: "ui_font_v3",
  fontCustom: "ui_font_custom_v3",
  fallback: "ui_font_fallback_v3",
  fallbackCustom: "ui_font_fallback_custom_v3",
};

const SCALE_STORAGE_KEY = "font_scale_v1";

/**
 * Legacy v1/v2 body keys used solely for one-time read-only migration when
 * `ui_font_v3` has not yet been persisted.
 */
const LEGACY_V1_BODY_KEYS = {
  font: "body_font_v1",
  fontCustom: "body_font_custom_v1",
  fallback: "body_chinese_fallback_v1",
  fallbackCustom: "body_chinese_fallback_custom_v1",
} as const;

const LEGACY_V2_BODY_KEYS: Record<
  FontThemeMode,
  Record<keyof UiFontProfile, string>
> = {
  light: {
    font: "body_font_light_v2",
    fontCustom: "body_font_custom_light_v2",
    fallback: "body_chinese_fallback_light_v2",
    fallbackCustom: "body_chinese_fallback_custom_light_v2",
  },
  dark: {
    font: "body_font_dark_v2",
    fontCustom: "body_font_custom_dark_v2",
    fallback: "body_chinese_fallback_dark_v2",
    fallbackCustom: "body_chinese_fallback_custom_dark_v2",
  },
};

const LEGACY_DEFAULT_BODY_FONTS = new Set<UiFontKey>(["geist", "jetbrains"]);

const UI_FONT_KEYS = new Set<UiFontKey>([
  "system",
  "geist",
  "inter",
  "jetbrains",
  "serif",
  "custom",
]);

const FALLBACK_FONT_KEYS = new Set<FallbackFontKey>([
  "system",
  "sourceHanSerif",
  "custom",
]);

const UI_FONT_CHAINS: Record<Exclude<UiFontKey, "custom">, string> = {
  system: 'ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif',
  geist: '"Geist Variable", ui-sans-serif, system-ui, sans-serif',
  inter: '"Inter Variable", ui-sans-serif, system-ui, sans-serif',
  jetbrains: '"JetBrains Mono Variable", ui-monospace, monospace',
  serif: '"Instrument Serif", Georgia, "Times New Roman", serif',
};

function customTailChain(): string {
  return 'ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif';
}

export function quoteFontFamily(family: string): string {
  const sanitized = family.replace(/[\u0000-\u001f\u007f]/g, " ");
  return `"${sanitized.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
}

function fallbackFontFamily(
  key: FallbackFontKey,
  customFamily: string,
): string | null {
  if (key === "sourceHanSerif") {
    return '"Source Han Serif SC VF", "思源宋体 VF"';
  }
  if (key === "custom" && customFamily.trim()) {
    return quoteFontFamily(customFamily.trim());
  }
  return null;
}

function insertBeforeTail(chain: string, fallback: string): string {
  const separator = chain.indexOf(",");
  if (separator === -1) return `${chain}, ${fallback}`;
  return `${chain.slice(0, separator)}, ${fallback}${chain.slice(separator)}`;
}

function primaryFontChain(key: UiFontKey, customFamily: string): string {
  if (key === "custom" && customFamily.trim()) {
    return `${quoteFontFamily(customFamily.trim())}, ${customTailChain()}`;
  }
  return UI_FONT_CHAINS[key === "custom" ? "system" : key];
}

export function uiFontPreviewFamily(
  key: UiFontKey,
  customFamily = "",
): string {
  return primaryFontChain(key, customFamily);
}

export function fallbackFontPreviewFamily(
  key: FallbackFontKey,
  customFamily = "",
): string | null {
  return fallbackFontFamily(key, customFamily);
}

export function resolveUiFontFamily(profile: UiFontProfile): string {
  const fallback = fallbackFontFamily(profile.fallback, profile.fallbackCustom);
  const isEffectiveSystem =
    profile.font === "system" ||
    (profile.font === "custom" && profile.fontCustom.trim() === "");

  if (isEffectiveSystem) {
    if (!fallback) {
      return UI_FONT_CHAINS.system;
    }
    // Keep Latin on the native OS UI font (Segoe UI / San Francisco) while
    // placing the user's optional fallback before generic ui-sans-serif so CJK
    // glyphs actually hit the chosen fallback on Windows WebView2.
    return `-apple-system, "Segoe UI", ${fallback}, ui-sans-serif, system-ui, sans-serif`;
  }

  const base = primaryFontChain(profile.font, profile.fontCustom);
  return fallback ? insertBeforeTail(base, fallback) : base;
}

function getHtml(): HTMLElement | null {
  if (typeof document === "undefined") return null;
  return document.documentElement;
}

export function applyUiFont(
  key: UiFontKey,
  customFamily = "",
  fallback: FallbackFontKey = "system",
  fallbackCustom = "",
) {
  const html = getHtml();
  if (!html) return;

  // Clean up legacy split attributes/overrides if present from earlier sessions.
  delete html.dataset.displayFont;
  delete html.dataset.bodyFont;
  html.style.removeProperty("--font-display");
  html.style.removeProperty("--font-body");

  const hasCustomPrimary = key === "custom" && Boolean(customFamily.trim());
  html.dataset.uiFont = hasCustomPrimary
    ? "custom"
    : key === "custom"
      ? "system"
      : key;

  const hasCustomFallback = Boolean(
    fallbackFontFamily(fallback, fallbackCustom),
  );
  if (!hasCustomPrimary && !hasCustomFallback) {
    html.style.removeProperty("--font-ui");
    return;
  }

  html.style.setProperty(
    "--font-ui",
    resolveUiFontFamily({
      font: key,
      fontCustom: customFamily,
      fallback,
      fallbackCustom,
    }),
  );
}

let appliedFontScale = DEFAULT_FONT_PREFERENCES.scale;
const fontScaleListeners = new Set<() => void>();

export function getAppliedFontScale(): number {
  return appliedFontScale;
}

export function subscribeAppliedFontScale(listener: () => void): () => void {
  fontScaleListeners.add(listener);
  return () => fontScaleListeners.delete(listener);
}

export function applyFontScale(scale: number) {
  const html = getHtml();
  if (!html) return;
  const clamped = Math.min(Math.max(scale, 0.75), 1.5);
  html.style.setProperty("--font-scale", String(clamped));
  if (clamped === appliedFontScale) return;
  appliedFontScale = clamped;
  for (const listener of fontScaleListeners) listener();
}

export function applyFontPreferences(prefs: FontPreferences) {
  cachedPreferences = { ...prefs };
  applyUiFont(prefs.font, prefs.fontCustom, prefs.fallback, prefs.fallbackCustom);
  applyFontScale(prefs.scale);
}

function coerceScale(value: unknown): number {
  if (typeof value !== "string") return DEFAULT_FONT_PREFERENCES.scale;
  const parsed = Number.parseFloat(value);
  if (!Number.isFinite(parsed)) return DEFAULT_FONT_PREFERENCES.scale;
  return Math.min(Math.max(parsed, 0.75), 1.5);
}

function isUiFontKey(value: unknown): value is UiFontKey {
  return typeof value === "string" && UI_FONT_KEYS.has(value as UiFontKey);
}

function isFallbackFontKey(value: unknown): value is FallbackFontKey {
  return (
    typeof value === "string" &&
    FALLBACK_FONT_KEYS.has(value as FallbackFontKey)
  );
}

type RawUiFontProfile = {
  [Key in keyof UiFontProfile]: string | null;
};

async function readSetting(key: string): Promise<string | null> {
  try {
    return await invoke("get_setting", { key });
  } catch {
    return null;
  }
}

async function readRawProfile(
  keys: Record<keyof UiFontProfile, string>,
): Promise<RawUiFontProfile> {
  const fields = Object.keys(keys) as (keyof UiFontProfile)[];
  const values = await Promise.all(
    fields.map((field) => readSetting(keys[field])),
  );
  return Object.fromEntries(
    fields.map((field, index) => [field, values[index]]),
  ) as RawUiFontProfile;
}

function resolveV3Profile(raw: RawUiFontProfile): UiFontProfile {
  return {
    font: isUiFontKey(raw.font) ? raw.font : DEFAULT_FONT_PROFILE.font,
    fontCustom: raw.fontCustom ?? DEFAULT_FONT_PROFILE.fontCustom,
    fallback: isFallbackFontKey(raw.fallback)
      ? raw.fallback
      : DEFAULT_FONT_PROFILE.fallback,
    fallbackCustom: raw.fallbackCustom ?? DEFAULT_FONT_PROFILE.fallbackCustom,
  };
}

function migrateLegacyBodyProfile(
  v2Raw: RawUiFontProfile,
  v1Raw: RawUiFontProfile,
): UiFontProfile {
  const legacyFont = isUiFontKey(v2Raw.font)
    ? v2Raw.font
    : isUiFontKey(v1Raw.font)
      ? v1Raw.font
      : null;
  const legacyCustom = (v2Raw.fontCustom ?? v1Raw.fontCustom ?? "").trim();

  let font: UiFontKey = DEFAULT_FONT_PROFILE.font;
  let fontCustom = "";
  if (legacyFont === "custom" && legacyCustom) {
    font = "custom";
    fontCustom = legacyCustom;
  } else if (
    legacyFont &&
    legacyFont !== "custom" &&
    !LEGACY_DEFAULT_BODY_FONTS.has(legacyFont)
  ) {
    font = legacyFont;
    fontCustom = "";
  }

  const legacyFallback = isFallbackFontKey(v2Raw.fallback)
    ? v2Raw.fallback
    : isFallbackFontKey(v1Raw.fallback)
      ? v1Raw.fallback
      : "system";
  const legacyFallbackCustom = (
    v2Raw.fallbackCustom ??
    v1Raw.fallbackCustom ??
    ""
  ).trim();

  let fallback: FallbackFontKey = DEFAULT_FONT_PROFILE.fallback;
  let fallbackCustom = "";
  if (legacyFallback === "sourceHanSerif") {
    fallback = "sourceHanSerif";
  } else if (legacyFallback === "custom" && legacyFallbackCustom) {
    fallback = "custom";
    fallbackCustom = legacyFallbackCustom;
  }

  return { font, fontCustom, fallback, fallbackCustom };
}

const PROFILE_FIELDS = Object.keys(
  DEFAULT_FONT_PROFILE,
) as (keyof UiFontProfile)[];

let loadPromise: Promise<FontPreferences> | null = null;
let cachedPreferences: FontPreferences = { ...DEFAULT_FONT_PREFERENCES };
const fieldRevisions: Record<keyof UiFontProfile, number> = {
  font: 0,
  fontCustom: 0,
  fallback: 0,
  fallbackCustom: 0,
};
let scaleRevision = 0;

function mergeLoadedProfile(
  loaded: UiFontProfile,
  revisionsAtStart: Record<keyof UiFontProfile, number>,
): UiFontProfile {
  const merged = { ...loaded };
  for (const field of PROFILE_FIELDS) {
    if (fieldRevisions[field] !== revisionsAtStart[field]) {
      Object.assign(merged, { [field]: cachedPreferences[field] });
    }
  }
  return merged;
}

async function performFontPreferencesLoad(
  legacySourceMode: FontThemeMode,
): Promise<FontPreferences> {
  const revisionsAtStart = {
    fields: { ...fieldRevisions },
    scale: scaleRevision,
  };

  const [v3Raw, scaleRaw] = await Promise.all([
    readRawProfile(V3_STORAGE_KEYS),
    readSetting(SCALE_STORAGE_KEY),
  ]);

  let loadedProfile: UiFontProfile;
  let missingV3Fields: (keyof UiFontProfile)[] = [];

  if (isUiFontKey(v3Raw.font)) {
    loadedProfile = resolveV3Profile(v3Raw);
    missingV3Fields = PROFILE_FIELDS.filter((field) => {
      if (field === "font") return !isUiFontKey(v3Raw.font);
      if (field === "fallback") return !isFallbackFontKey(v3Raw.fallback);
      return v3Raw[field] === null;
    });
  } else {
    const [v2Raw, v1Raw] = await Promise.all([
      readRawProfile(LEGACY_V2_BODY_KEYS[legacySourceMode]),
      readRawProfile(LEGACY_V1_BODY_KEYS),
    ]);
    loadedProfile = migrateLegacyBodyProfile(v2Raw, v1Raw);
    missingV3Fields = [...PROFILE_FIELDS];
  }

  const mergedProfile = mergeLoadedProfile(
    loadedProfile,
    revisionsAtStart.fields,
  );
  const preferences: FontPreferences = {
    ...mergedProfile,
    scale:
      scaleRevision === revisionsAtStart.scale
        ? coerceScale(scaleRaw)
        : cachedPreferences.scale,
  };
  cachedPreferences = { ...preferences };

  const fieldsToPersist = missingV3Fields.filter(
    (field) => fieldRevisions[field] === revisionsAtStart.fields[field],
  );
  if (fieldsToPersist.length > 0) {
    await Promise.all(
      fieldsToPersist.map((field) =>
        writeSetting(V3_STORAGE_KEYS[field], preferences[field]),
      ),
    );
  }

  return { ...cachedPreferences };
}

export function loadFontPreferences(
  legacySourceMode: FontThemeMode = "dark",
): Promise<FontPreferences> {
  if (!loadPromise) {
    loadPromise = performFontPreferencesLoad(legacySourceMode).finally(() => {
      loadPromise = null;
    });
  }
  return loadPromise;
}

const settingWriteChains = new Map<string, Promise<void>>();

function writeSetting(key: string, value: string): Promise<void> {
  const previous = settingWriteChains.get(key) ?? Promise.resolve();
  const next = previous.then(async () => {
    try {
      await invoke("set_setting", { key, value });
    } catch {
      // 偏好类设置写入失败不应中断 UI；fall through 静默
    }
  });
  settingWriteChains.set(key, next);
  return next.then(() => {
    if (settingWriteChains.get(key) === next) {
      settingWriteChains.delete(key);
    }
  });
}

function updateCachedProfile(patch: Partial<UiFontProfile>): UiFontProfile {
  for (const field of Object.keys(patch) as (keyof UiFontProfile)[]) {
    fieldRevisions[field] += 1;
  }
  cachedPreferences = { ...cachedPreferences, ...patch };
  applyUiFont(
    cachedPreferences.font,
    cachedPreferences.fontCustom,
    cachedPreferences.fallback,
    cachedPreferences.fallbackCustom,
  );
  return cachedPreferences;
}

export async function saveUiFont(
  key: UiFontKey,
  customFamily = "",
): Promise<void> {
  updateCachedProfile({
    font: key,
    fontCustom: customFamily,
  });
  await Promise.all([
    writeSetting(V3_STORAGE_KEYS.font, key),
    writeSetting(V3_STORAGE_KEYS.fontCustom, customFamily),
  ]);
}

export async function saveFallbackFont(
  key: FallbackFontKey,
  customFamily = "",
): Promise<void> {
  updateCachedProfile({
    fallback: key,
    fallbackCustom: customFamily,
  });
  await Promise.all([
    writeSetting(V3_STORAGE_KEYS.fallback, key),
    writeSetting(V3_STORAGE_KEYS.fallbackCustom, customFamily),
  ]);
}

export async function saveFontScale(scale: number): Promise<void> {
  scaleRevision += 1;
  cachedPreferences = { ...cachedPreferences, scale };
  applyFontScale(scale);
  await writeSetting(SCALE_STORAGE_KEY, String(scale));
}
