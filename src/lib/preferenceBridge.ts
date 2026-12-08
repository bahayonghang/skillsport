import { invoke } from "@/lib/ipc";
import { readPersistedFlavor } from "@/stores/themeStore";

/**
 * 1.1.4 preference bridge (spec §6.2, D18).
 *
 * Five 1.x preferences live only in WebView2 localStorage, which the 2.0 GPUI
 * app cannot read. On startup 1.x copies them into SQLite settings under new
 * `*_v2` keys. Missing or illegal values are skipped so 2.0 uses its own
 * defaults. The bridge only reads the old keys and never deletes them, so a
 * rollback to an older 1.x keeps working.
 */

const LANGUAGE_STORAGE_KEY = "i18nextLng";
const SIDEBAR_PINNED_STORAGE_KEY = "central.sidebarPinned";
const LOG_DENSITY_STORAGE_KEY = "skillport.logs.density";
const SECTIONS_COLLAPSED_STORAGE_KEY = "settings.sectionCollapsed.v1";

/** Must match `settings_sections_collapsed_v2` validation in `settings_policy.rs`. */
const SECTION_ID_PATTERN = /^[A-Za-z0-9_.-]{1,64}$/;
const SECTIONS_MAX_ENTRIES = 64;
const SECTIONS_MAX_SERIALIZED = 4096;

export const PREFERENCE_BRIDGE_KEYS = [
  "ui_language_v2",
  "theme_v2",
  "central_sidebar_pinned_v2",
  "logs_density_v2",
  "settings_sections_collapsed_v2",
] as const;

export type PreferenceBridgeKey = (typeof PREFERENCE_BRIDGE_KEYS)[number];
export type PreferenceBridgeValues = Partial<Record<PreferenceBridgeKey, string>>;

function readStorage(key: string): string | null {
  try {
    return globalThis.localStorage?.getItem(key) ?? null;
  } catch {
    return null;
  }
}

function bridgeLanguage(raw: string | null): string | undefined {
  const value = raw?.trim().toLowerCase();
  if (!value) return undefined;
  if (value === "en" || value.startsWith("en-")) return "en";
  if (value === "zh" || value.startsWith("zh-")) return "zh";
  return undefined;
}

function bridgeTheme(): string | undefined {
  let flavor;
  try {
    flavor = readPersistedFlavor();
  } catch {
    return undefined;
  }
  if (flavor === "glass-light") return "light";
  if (flavor === "glass-dark") return "dark";
  return undefined;
}

function bridgeBoolean(raw: string | null): string | undefined {
  return raw === "true" || raw === "false" ? raw : undefined;
}

function bridgeDensity(raw: string | null): string | undefined {
  return raw === "compact" || raw === "comfortable" ? raw : undefined;
}

function bridgeCollapsedSections(raw: string | null): string | undefined {
  if (!raw) return undefined;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return undefined;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return undefined;
  }
  const entries = Object.entries(parsed).filter(
    (entry): entry is [string, boolean] =>
      typeof entry[1] === "boolean" && SECTION_ID_PATTERN.test(entry[0]),
  );
  if (entries.length === 0 || entries.length > SECTIONS_MAX_ENTRIES) {
    return undefined;
  }
  const serialized = JSON.stringify(Object.fromEntries(entries));
  return serialized.length <= SECTIONS_MAX_SERIALIZED ? serialized : undefined;
}

/**
 * Read the 1.x localStorage preferences and map them to 2.0 settings values.
 * Call before `themeStore.init()`, which rewrites the theme key and drops the
 * legacy Catppuccin keys.
 */
export function collectPreferenceBridgeValues(): PreferenceBridgeValues {
  const candidates: [PreferenceBridgeKey, string | undefined][] = [
    ["ui_language_v2", bridgeLanguage(readStorage(LANGUAGE_STORAGE_KEY))],
    ["theme_v2", bridgeTheme()],
    ["central_sidebar_pinned_v2", bridgeBoolean(readStorage(SIDEBAR_PINNED_STORAGE_KEY))],
    ["logs_density_v2", bridgeDensity(readStorage(LOG_DENSITY_STORAGE_KEY))],
    [
      "settings_sections_collapsed_v2",
      bridgeCollapsedSections(readStorage(SECTIONS_COLLAPSED_STORAGE_KEY)),
    ],
  ];
  const values: PreferenceBridgeValues = {};
  for (const [key, value] of candidates) {
    if (value !== undefined) values[key] = value;
  }
  return values;
}

/**
 * Persist bridged values in one `set_settings` batch, skipping keys whose
 * stored value already matches so a normal launch writes nothing. Best
 * effort: any failure is swallowed and startup continues.
 */
export async function runPreferenceBridge(values: PreferenceBridgeValues): Promise<void> {
  const pending = Object.entries(values) as [PreferenceBridgeKey, string][];
  if (pending.length === 0) return;

  let current: Record<string, string | null> = {};
  try {
    current = await invoke("get_settings", { keys: [...PREFERENCE_BRIDGE_KEYS] });
  } catch {
    // Unknown stored state: write every bridged value.
  }

  const changed = Object.fromEntries(
    pending.filter(([key, value]) => current[key] !== value),
  );
  if (Object.keys(changed).length === 0) return;

  try {
    await invoke("set_settings", { values: changed });
  } catch {
    // A preference copy must never block startup; the next launch retries.
  }
}
