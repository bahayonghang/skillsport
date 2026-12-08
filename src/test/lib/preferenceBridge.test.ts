import { beforeEach, describe, expect, it } from "vitest";

import {
  PREFERENCE_BRIDGE_KEYS,
  collectPreferenceBridgeValues,
  runPreferenceBridge,
} from "@/lib/preferenceBridge";
import { ipcInvokeCalls, mockIpcCommands } from "@/test/support/ipcMock";

const V2_KEYS = [
  "ui_language_v2",
  "theme_v2",
  "central_sidebar_pinned_v2",
  "logs_density_v2",
  "settings_sections_collapsed_v2",
];

function seed(values: Record<string, string>) {
  for (const [key, value] of Object.entries(values)) {
    localStorage.setItem(key, value);
  }
}

function allMissing() {
  return Object.fromEntries(V2_KEYS.map((key) => [key, null]));
}

describe("preference bridge", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("names exactly the five 2.0 settings keys", () => {
    expect([...PREFERENCE_BRIDGE_KEYS].sort()).toEqual([...V2_KEYS].sort());
  });

  it("maps every 1.x localStorage preference to its 2.0 settings value", () => {
    seed({
      i18nextLng: "en-US",
      "skillport-theme": "glass-light",
      "central.sidebarPinned": "true",
      "skillport.logs.density": "compact",
      "settings.sectionCollapsed.v1": JSON.stringify({
        "ai-provider": true,
        "github-pat": false,
      }),
    });

    expect(collectPreferenceBridgeValues()).toEqual({
      ui_language_v2: "en",
      theme_v2: "light",
      central_sidebar_pinned_v2: "true",
      logs_density_v2: "compact",
      settings_sections_collapsed_v2: '{"ai-provider":true,"github-pat":false}',
    });
  });

  it("maps glass-dark, zh variants, unpinned and comfortable density", () => {
    seed({
      i18nextLng: "zh-CN",
      "skillport-theme": "glass-dark",
      "central.sidebarPinned": "false",
      "skillport.logs.density": "comfortable",
    });

    expect(collectPreferenceBridgeValues()).toEqual({
      ui_language_v2: "zh",
      theme_v2: "dark",
      central_sidebar_pinned_v2: "false",
      logs_density_v2: "comfortable",
    });
  });

  it.each([
    ["latte", "light"],
    ["claude-light", "light"],
    ["mocha", "dark"],
    ["macchiato", "dark"],
    ["frappe", "dark"],
    ["claude-dark", "dark"],
  ])("falls back to the legacy catppuccin flavor %s -> %s", (legacy, theme) => {
    seed({ "catppuccin-flavor": legacy });
    expect(collectPreferenceBridgeValues()).toEqual({ theme_v2: theme });
  });

  it("prefers the current theme key over a leftover legacy flavor", () => {
    seed({ "skillport-theme": "glass-dark", "catppuccin-flavor": "latte" });
    expect(collectPreferenceBridgeValues()).toEqual({ theme_v2: "dark" });
  });

  it("writes nothing for missing preferences so 2.0 uses its defaults", () => {
    expect(collectPreferenceBridgeValues()).toEqual({});
  });

  it("drops illegal values instead of guessing", () => {
    seed({
      i18nextLng: "fr",
      "skillport-theme": "mocha",
      "catppuccin-flavor": "solarized",
      "central.sidebarPinned": "yes",
      "skillport.logs.density": "dense",
      "settings.sectionCollapsed.v1": "{not json",
    });
    expect(collectPreferenceBridgeValues()).toEqual({});
  });

  it.each([
    ["an array", "[true,false]"],
    ["null", "null"],
    ["a string", '"collapsed"'],
    ["an object without boolean entries", '{"ai-provider":"yes"}'],
    ["an empty object", "{}"],
  ])("omits collapsed sections stored as %s", (_label, raw) => {
    seed({ "settings.sectionCollapsed.v1": raw });
    expect(collectPreferenceBridgeValues()).toEqual({});
  });

  it("keeps only boolean entries with ids the settings policy accepts", () => {
    seed({
      "settings.sectionCollapsed.v1": JSON.stringify({
        "ai-provider": true,
        count: 3,
        "bad id": true,
        [`${"a".repeat(65)}`]: false,
        "github-pat": false,
      }),
    });
    expect(collectPreferenceBridgeValues()).toEqual({
      settings_sections_collapsed_v2: '{"ai-provider":true,"github-pat":false}',
    });
  });

  it("returns nothing when localStorage throws", () => {
    const original = globalThis.localStorage;
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      get() {
        throw new Error("storage disabled");
      },
    });
    try {
      expect(collectPreferenceBridgeValues()).toEqual({});
    } finally {
      Object.defineProperty(globalThis, "localStorage", {
        value: original,
        configurable: true,
        writable: true,
      });
    }
  });

  it("writes only values that differ from settings in one batch", async () => {
    mockIpcCommands({
      get_settings: { ...allMissing(), theme_v2: "light", logs_density_v2: "comfortable" },
      set_settings: null,
    });

    await runPreferenceBridge({
      theme_v2: "light",
      logs_density_v2: "compact",
      ui_language_v2: "en",
    });

    expect(ipcInvokeCalls("get_settings")).toEqual([
      { command: "get_settings", args: { keys: [...PREFERENCE_BRIDGE_KEYS] } },
    ]);
    expect(ipcInvokeCalls("set_settings")).toEqual([
      {
        command: "set_settings",
        args: { values: { logs_density_v2: "compact", ui_language_v2: "en" } },
      },
    ]);
  });

  it("skips IPC entirely when there is nothing to bridge", async () => {
    mockIpcCommands({ get_settings: allMissing(), set_settings: null });
    await runPreferenceBridge({});
    expect(ipcInvokeCalls()).toEqual([]);
  });

  it("does not write when settings already match", async () => {
    mockIpcCommands({
      get_settings: { ...allMissing(), theme_v2: "dark" },
      set_settings: null,
    });
    await runPreferenceBridge({ theme_v2: "dark" });
    expect(ipcInvokeCalls("set_settings")).toEqual([]);
  });

  it("still writes everything when reading settings fails", async () => {
    mockIpcCommands({
      get_settings: () => {
        throw new Error("db busy");
      },
      set_settings: null,
    });
    await runPreferenceBridge({ theme_v2: "dark" });
    expect(ipcInvokeCalls("set_settings")).toEqual([
      { command: "set_settings", args: { values: { theme_v2: "dark" } } },
    ]);
  });

  it("swallows write failures so startup continues", async () => {
    mockIpcCommands({
      get_settings: allMissing(),
      set_settings: () => {
        throw new Error("setting_value_invalid");
      },
    });
    await expect(runPreferenceBridge({ theme_v2: "dark" })).resolves.toBeUndefined();
  });

  it("never removes the 1.x localStorage keys", async () => {
    seed({
      i18nextLng: "en",
      "skillport-theme": "glass-light",
      "central.sidebarPinned": "true",
      "skillport.logs.density": "compact",
      "settings.sectionCollapsed.v1": '{"ai-provider":true}',
      "catppuccin-flavor": "latte",
    });
    mockIpcCommands({ get_settings: allMissing(), set_settings: null });

    await runPreferenceBridge(collectPreferenceBridgeValues());

    expect(localStorage.getItem("i18nextLng")).toBe("en");
    expect(localStorage.getItem("skillport-theme")).toBe("glass-light");
    expect(localStorage.getItem("central.sidebarPinned")).toBe("true");
    expect(localStorage.getItem("skillport.logs.density")).toBe("compact");
    expect(localStorage.getItem("settings.sectionCollapsed.v1")).toBe('{"ai-provider":true}');
    expect(localStorage.getItem("catppuccin-flavor")).toBe("latte");
  });
});
