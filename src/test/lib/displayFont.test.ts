import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";

import { invoke } from "@/lib/ipc";

vi.mock("@/lib/ipc", () => ({
  invoke: vi.fn(),
}));

import {
  DEFAULT_FONT_PREFERENCES,
  FALLBACK_FONT_OPTIONS,
  FONT_SCALE_OPTIONS,
  UI_FONT_OPTIONS,
  applyFontPreferences,
  applyFontScale,
  applyUiFont,
  loadFontPreferences,
  resolveUiFontFamily,
  saveFallbackFont,
  saveUiFont,
} from "@/lib/displayFont";

function resetHtml() {
  const html = document.documentElement;
  delete html.dataset.uiFont;
  delete html.dataset.displayFont;
  delete html.dataset.bodyFont;
  html.style.removeProperty("--font-ui");
  html.style.removeProperty("--font-display");
  html.style.removeProperty("--font-body");
  html.style.removeProperty("--font-scale");
}

async function loadFreshDisplayFontModule() {
  vi.resetModules();
  return import("@/lib/displayFont");
}

describe("displayFont", () => {
  beforeEach(() => {
    resetHtml();
    vi.mocked(invoke).mockReset();
  });
  afterEach(() => resetHtml());

  it("exposes unified UI font options with System first and optional fallback options", () => {
    expect(UI_FONT_OPTIONS.map((option) => option.key)).toEqual([
      "system",
      "geist",
      "inter",
      "jetbrains",
      "serif",
      "custom",
    ]);
    expect(FALLBACK_FONT_OPTIONS.map((option) => option.key)).toEqual([
      "system",
      "sourceHanSerif",
      "custom",
    ]);
    expect(FONT_SCALE_OPTIONS.map((o) => o.value)).toEqual([0.875, 1, 1.125]);
    expect(DEFAULT_FONT_PREFERENCES).toEqual({
      font: "system",
      fontCustom: "",
      fallback: "system",
      fallbackCustom: "",
      scale: 1,
    });
  });

  it("applies preset UI font via data-ui-font and clears legacy split attributes", () => {
    document.documentElement.dataset.displayFont = "geist";
    document.documentElement.dataset.bodyFont = "jetbrains";
    document.documentElement.style.setProperty("--font-ui", "stale");
    document.documentElement.style.setProperty("--font-display", "stale");
    document.documentElement.style.setProperty("--font-body", "stale");

    applyUiFont("serif");
    expect(document.documentElement.dataset.uiFont).toBe("serif");
    expect(document.documentElement.dataset.displayFont).toBeUndefined();
    expect(document.documentElement.dataset.bodyFont).toBeUndefined();
    expect(document.documentElement.style.getPropertyValue("--font-ui")).toBe(
      "",
    );
    expect(
      document.documentElement.style.getPropertyValue("--font-display"),
    ).toBe("");
    expect(document.documentElement.style.getPropertyValue("--font-body")).toBe(
      "",
    );
  });

  it("falls back to system when custom UI font has empty family", () => {
    applyUiFont("custom", "   ");
    expect(document.documentElement.dataset.uiFont).toBe("system");
    expect(document.documentElement.style.getPropertyValue("--font-ui")).toBe(
      "",
    );
  });

  it("places optional fallback before generic ui-sans-serif when primary is system", () => {
    applyUiFont("system", "", "sourceHanSerif");
    expect(document.documentElement.dataset.uiFont).toBe("system");
    expect(document.documentElement.style.getPropertyValue("--font-ui")).toBe(
      '-apple-system, "Segoe UI", "Source Han Serif SC VF", "思源宋体 VF", ui-sans-serif, system-ui, sans-serif',
    );
  });

  it("inserts optional fallback after a named preset primary without bundling assets", () => {
    applyUiFont("geist", "", "sourceHanSerif");
    expect(document.documentElement.style.getPropertyValue("--font-ui")).toBe(
      '"Geist Variable", "Source Han Serif SC VF", "思源宋体 VF", ui-sans-serif, system-ui, sans-serif',
    );
  });

  it("quotes and sanitizes custom primary and fallback families", () => {
    applyUiFont("custom", 'Line\nBreak" Font', "custom", 'Noto "Serif" CJK');
    const value = document.documentElement.style.getPropertyValue("--font-ui");
    expect(document.documentElement.dataset.uiFont).toBe("custom");
    expect(value).toContain('"Line Break\\" Font"');
    expect(value).toContain('"Noto \\"Serif\\" CJK"');
    expect(value).not.toContain("\n");
  });

  it("treats an empty custom fallback as System", () => {
    applyUiFont("inter", "", "custom", "   ");
    expect(document.documentElement.dataset.uiFont).toBe("inter");
    expect(document.documentElement.style.getPropertyValue("--font-ui")).toBe(
      "",
    );
  });

  it("clamps font scale into [0.75, 1.5]", () => {
    applyFontScale(2);
    expect(
      document.documentElement.style.getPropertyValue("--font-scale"),
    ).toBe("1.5");
    applyFontScale(0);
    expect(
      document.documentElement.style.getPropertyValue("--font-scale"),
    ).toBe("0.75");
    applyFontScale(1);
    expect(
      document.documentElement.style.getPropertyValue("--font-scale"),
    ).toBe("1");
  });

  it("applyFontPreferences applies both font and scale together", () => {
    applyFontPreferences({
      font: "inter",
      fontCustom: "",
      fallback: "sourceHanSerif",
      fallbackCustom: "",
      scale: 1.125,
    });
    expect(document.documentElement.dataset.uiFont).toBe("inter");
    expect(document.documentElement.style.getPropertyValue("--font-ui")).toBe(
      resolveUiFontFamily({
        font: "inter",
        fontCustom: "",
        fallback: "sourceHanSerif",
        fallbackCustom: "",
      }),
    );
    expect(
      document.documentElement.style.getPropertyValue("--font-scale"),
    ).toBe("1.125");
  });

  it("migrates fresh installs to System default and persists v3 keys", async () => {
    const mod = await loadFreshDisplayFontModule();
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_setting") return null;
      return undefined;
    });

    const prefs = await mod.loadFontPreferences("dark");
    expect(prefs).toEqual(mod.DEFAULT_FONT_PREFERENCES);
    expect(invoke).toHaveBeenCalledWith("set_setting", {
      key: "ui_font_v3",
      value: "system",
    });
    expect(invoke).toHaveBeenCalledWith("set_setting", {
      key: "ui_font_custom_v3",
      value: "",
    });
    expect(invoke).toHaveBeenCalledWith("set_setting", {
      key: "ui_font_fallback_v3",
      value: "system",
    });
    expect(invoke).toHaveBeenCalledWith("set_setting", {
      key: "ui_font_fallback_custom_v3",
      value: "",
    });
  });

  it("migrates legacy default geist/jetbrains body fonts to System while keeping fallback", async () => {
    for (const legacyDefault of ["geist", "jetbrains"] as const) {
      vi.mocked(invoke).mockReset();
      const mod = await loadFreshDisplayFontModule();
      const stored: Record<string, string> = {
        body_font_dark_v2: legacyDefault,
        body_font_custom_dark_v2: "",
        body_chinese_fallback_dark_v2: "sourceHanSerif",
        body_chinese_fallback_custom_dark_v2: "",
        font_scale_v1: "1.125",
      };
      vi.mocked(invoke).mockImplementation(async (command, args) => {
        if (command === "get_setting") {
          return stored[(args as { key: string }).key] ?? null;
        }
        return undefined;
      });

      const prefs = await mod.loadFontPreferences("dark");
      expect(prefs).toEqual({
        font: "system",
        fontCustom: "",
        fallback: "sourceHanSerif",
        fallbackCustom: "",
        scale: 1.125,
      });
    }
  });

  it("preserves explicit non-default legacy body presets and custom fonts on upgrade", async () => {
    const mod = await loadFreshDisplayFontModule();
    const stored: Record<string, string> = {
      body_font_light_v2: "custom",
      body_font_custom_light_v2: "LXGW WenKai",
      body_chinese_fallback_light_v2: "custom",
      body_chinese_fallback_custom_light_v2: "Noto Serif CJK SC",
    };
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_setting") {
        return stored[(args as { key: string }).key] ?? null;
      }
      return undefined;
    });

    const prefs = await mod.loadFontPreferences("light");
    expect(prefs).toEqual({
      font: "custom",
      fontCustom: "LXGW WenKai",
      fallback: "custom",
      fallbackCustom: "Noto Serif CJK SC",
      scale: 1,
    });
  });

  it("preserves explicit inter from legacy v1 when v2 is absent", async () => {
    const mod = await loadFreshDisplayFontModule();
    const stored: Record<string, string> = {
      body_font_v1: "inter",
    };
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_setting") {
        return stored[(args as { key: string }).key] ?? null;
      }
      return undefined;
    });

    const prefs = await mod.loadFontPreferences("dark");
    expect(prefs.font).toBe("inter");
    expect(prefs.fontCustom).toBe("");
  });

  it("reads existing v3 preferences directly without re-running legacy migration", async () => {
    const mod = await loadFreshDisplayFontModule();
    const stored: Record<string, string> = {
      ui_font_v3: "geist",
      ui_font_custom_v3: "",
      ui_font_fallback_v3: "system",
      ui_font_fallback_custom_v3: "",
      body_font_dark_v2: "inter",
      font_scale_v1: "0.875",
    };
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_setting") {
        return stored[(args as { key: string }).key] ?? null;
      }
      return undefined;
    });

    const prefs = await mod.loadFontPreferences("dark");
    expect(prefs).toEqual({
      font: "geist",
      fontCustom: "",
      fallback: "system",
      fallbackCustom: "",
      scale: 0.875,
    });
    expect(invoke).not.toHaveBeenCalledWith("set_setting", expect.anything());
  });

  it("lets a concurrent user edit during load win over legacy migration", async () => {
    const mod = await loadFreshDisplayFontModule();
    let releaseReads!: () => void;
    const readsReleased = new Promise<void>((resolve) => {
      releaseReads = resolve;
    });
    const written = new Map<string, string>();
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_setting") {
        await readsReleased;
        const key = (args as { key: string }).key;
        return key === "body_chinese_fallback_dark_v2"
          ? "sourceHanSerif"
          : null;
      }
      if (command === "set_setting") {
        const { key, value } = args as { key: string; value: string };
        written.set(key, value);
      }
      return undefined;
    });

    const loading = mod.loadFontPreferences("dark");
    const saving = mod.saveUiFont("serif", "");
    releaseReads();

    const [loaded] = await Promise.all([loading, saving]);
    expect(loaded).toEqual({
      font: "serif",
      fontCustom: "",
      fallback: "sourceHanSerif",
      fallbackCustom: "",
      scale: 1,
    });
    expect(written.get("ui_font_v3")).toBe("serif");
    expect(written.get("ui_font_fallback_v3")).toBe("sourceHanSerif");
  });

  it("serializes same-key saves and updates DOM immediately", async () => {
    const written = new Map<string, string>();
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "set_setting") {
        const { key, value } = args as { key: string; value: string };
        written.set(key, value);
      }
      return undefined;
    });

    await saveUiFont("custom", "Maple Mono");
    await saveFallbackFont("custom", "PingFang SC");

    expect(written.get("ui_font_v3")).toBe("custom");
    expect(written.get("ui_font_custom_v3")).toBe("Maple Mono");
    expect(written.get("ui_font_fallback_v3")).toBe("custom");
    expect(written.get("ui_font_fallback_custom_v3")).toBe("PingFang SC");
    expect(document.documentElement.dataset.uiFont).toBe("custom");
    expect(
      document.documentElement.style.getPropertyValue("--font-ui"),
    ).toContain('"Maple Mono", "PingFang SC"');
  });

  it("deduplicates concurrent loadFontPreferences calls", async () => {
    const mod = await loadFreshDisplayFontModule();
    let calls = 0;
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_setting") {
        calls += 1;
        return "system";
      }
      return undefined;
    });
    await Promise.all([
      mod.loadFontPreferences("dark"),
      mod.loadFontPreferences("dark"),
    ]);
    // 4 v3 keys + 1 scale key = 5 reads once, not 10
    expect(calls).toBe(5);
  });

  it("persists using saveUiFont and saveFallbackFont from module exports", async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await saveUiFont("geist", "");
    expect(invoke).toHaveBeenCalledWith("set_setting", {
      key: "ui_font_v3",
      value: "geist",
    });
    expect(invoke).toHaveBeenCalledWith("set_setting", {
      key: "ui_font_custom_v3",
      value: "",
    });
  });

  it("keeps loadFontPreferences returning a cloned object", async () => {
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_setting") {
        const key = (args as { key: string }).key;
        if (key === "ui_font_v3") return "system";
        if (key === "ui_font_custom_v3") return "";
        if (key === "ui_font_fallback_v3") return "system";
        if (key === "ui_font_fallback_custom_v3") return "";
        if (key === "font_scale_v1") return "1";
      }
      return undefined;
    });
    const first = await loadFontPreferences("dark");
    first.font = "serif";
    const second = await loadFontPreferences("dark");
    expect(second.font).toBe("system");
  });
});
