import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { AppearanceSettingsSection } from "@/components/settings/AppearanceSettingsSection";
import { invoke } from "@/lib/ipc";
import { useWindowMaterialStore } from "@/stores/windowMaterialStore";
import {
  chooseSelectOption,
  useTypedFontFamily,
} from "@/test/support/selectOption";

vi.mock("@/lib/ipc", () => ({
  invoke: vi.fn(),
  isTauriRuntime: vi.fn(() => true),
}));

describe("AppearanceSettingsSection", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_setting") return null;
      return undefined;
    });
    useWindowMaterialStore.getState().reset();
    useWindowMaterialStore.setState({
      preference: "mica",
      state: { applied: "mica", reason: null, supported: true },
    });
  });

  afterEach(() => {
    useWindowMaterialStore.getState().reset();
  });

  it("renders unified top-header L2 glass cards with consecutive headings and no nested glass panels", () => {
    const { container } = render(
      <AppearanceSettingsSection flavor="glass-dark" onSetFlavor={vi.fn()} />,
    );

    const root = container.querySelector('[data-settings-section="appearance"]');
    expect(root).toBeTruthy();

    const themeRegion = screen.getByRole("region", { name: "主题" });
    const languageRegion = screen.getByRole("region", { name: "语言" });
    const densityRegion = screen.getByRole("region", { name: "字号" });
    const typographyRegion = screen.getByRole("region", { name: "字体" });
    const regions = [themeRegion, languageRegion, densityRegion, typographyRegion];

    for (const region of regions) {
      expect(region.tagName).toBe("SECTION");
      expect(region).toHaveClass("glass-panel", "rounded-card");
      expect(region.className).not.toContain("minmax(10rem,12rem)");
      expect(region.querySelector(".glass-panel")).toBeNull();
      expect(region.firstElementChild?.querySelector("[aria-expanded]")).toBeNull();
      expect(region.querySelector("[aria-controls^='settings-section-']")).toBeNull();

      const groupHeading = within(region).getByRole("heading", { level: 2 });
      expect(groupHeading).toHaveClass("font-heading");
    }

    expect(
      within(typographyRegion).queryByRole("heading", { name: "标题字体" }),
    ).toBeNull();
    expect(
      within(typographyRegion).queryByRole("heading", { name: "正文字体" }),
    ).toBeNull();
    expect(
      within(typographyRegion).getByRole("group", { name: "界面字体选项" }),
    ).toBeInTheDocument();
  });

  it("pairs Language and Font Size side-by-side on desktop while stacking on compact widths", async () => {
    render(
      <AppearanceSettingsSection flavor="glass-dark" onSetFlavor={vi.fn()} />,
    );

    const languageRegion = screen.getByRole("region", { name: "语言" });
    const densityRegion = screen.getByRole("region", { name: "字号" });
    const typographyRegion = screen.getByRole("region", { name: "字体" });

    const pairedRow = languageRegion.parentElement;
    expect(pairedRow).toBeTruthy();
    expect(densityRegion.parentElement).toBe(pairedRow);
    expect(typographyRegion.parentElement).not.toBe(pairedRow);
    expect(pairedRow).toHaveClass("grid", "grid-cols-1", "gap-4", "lg:grid-cols-2");

    const chineseButton = within(languageRegion).getByRole("button", {
      name: "中文",
    });
    const englishButton = within(languageRegion).getByRole("button", {
      name: "English",
    });
    expect(chineseButton).toHaveAttribute("aria-pressed", "true");
    expect(englishButton).toHaveAttribute("aria-pressed", "false");
    expect(englishButton).toBeEnabled();

    const spaciousButton = within(densityRegion).getByRole("button", {
      name: "宽松",
    });
    fireEvent.click(spaciousButton);
    expect(spaciousButton).toHaveAttribute("aria-pressed", "true");
    expect(within(densityRegion).getByText("113%")).toBeInTheDocument();
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "font_scale_v1",
        value: "1.125",
      });
    });
  });

  it("rebalances Theme previews and WindowMaterialSetting on a shared responsive grid without glass-canvas inside previews", () => {
    const onSetFlavor = vi.fn();
    render(
      <AppearanceSettingsSection
        flavor="glass-dark"
        onSetFlavor={onSetFlavor}
      />,
    );

    const themeRegion = screen.getByRole("region", { name: "主题" });
    const lightButton = within(themeRegion).getByRole("button", {
      name: "浅色玻璃",
    });
    const darkButton = within(themeRegion).getByRole("button", {
      name: "深色玻璃",
    });
    const materialBlock = within(themeRegion).getByTestId(
      "window-material-setting",
    );

    expect(lightButton).toHaveAttribute("data-theme-preview", "glass-light");
    expect(lightButton).toHaveAttribute("aria-pressed", "false");
    expect(darkButton).toHaveAttribute("data-theme-preview", "glass-dark");
    expect(darkButton).toHaveAttribute("aria-pressed", "true");

    expect(lightButton.querySelector('[data-theme="glass-light"]')).toBeTruthy();
    expect(darkButton.querySelector('[data-theme="glass-dark"]')).toBeTruthy();
    expect(lightButton.querySelector(".glass-canvas")).toBeNull();
    expect(darkButton.querySelector(".glass-canvas")).toBeNull();

    const themeGrid = materialBlock.parentElement;
    expect(themeGrid).toBeTruthy();
    expect(themeGrid).toHaveClass("grid", "grid-cols-1");
    expect(themeGrid?.className).toMatch(/lg:grid-cols-/);
    expect(themeGrid?.contains(lightButton)).toBe(true);
    expect(themeGrid?.contains(darkButton)).toBe(true);

    const previewGrid = lightButton.parentElement;
    expect(previewGrid).toHaveClass("grid", "sm:grid-cols-2");
    expect(previewGrid?.className).not.toContain("max-w-xl");

    fireEvent.click(lightButton);
    expect(onSetFlavor).toHaveBeenCalledWith("glass-light");
  });

  it("keeps Typography full-width with unified global font, optional fallback, overflow guards, and custom family support", async () => {
    const onSetFlavor = vi.fn();
    render(
      <AppearanceSettingsSection
        flavor="glass-dark"
        onSetFlavor={onSetFlavor}
      />,
    );

    const typographyRegion = screen.getByRole("region", { name: "字体" });
    expect(
      within(typographyRegion).queryByRole("button", { name: /暗色.*当前/ }),
    ).toBeNull();
    expect(
      within(typographyRegion).queryByRole("button", { name: /^亮色$/ }),
    ).toBeNull();

    const typographyGroup = within(typographyRegion).getByRole("group", {
      name: "界面字体选项",
    });

    const uiFontTrigger = within(typographyGroup).getByLabelText("界面字体");
    const fallbackTrigger =
      within(typographyGroup).getByLabelText("回退字体（可选）");
    const pickerGrid = uiFontTrigger.closest(".grid");
    expect(pickerGrid).toBe(fallbackTrigger.closest(".grid"));
    expect(pickerGrid).toHaveClass("grid", "sm:grid-cols-2");

    await chooseSelectOption(uiFontTrigger, "Instrument Serif");
    await useTypedFontFamily(fallbackTrigger, "IBM Plex Sans");

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "ui_font_v3",
        value: "serif",
      });
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "ui_font_fallback_v3",
        value: "custom",
      });
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "ui_font_fallback_custom_v3",
        value: "IBM Plex Sans",
      });
    });
    expect(onSetFlavor).not.toHaveBeenCalled();

    const specimens = within(typographyGroup).getAllByText("SkillPort 技能管理");
    expect(specimens).toHaveLength(1);
    const specimenFamily = (specimens[0].parentElement as HTMLElement).style
      .fontFamily;
    expect(specimenFamily).toContain("Instrument Serif");
    expect(specimenFamily).toContain("IBM Plex Sans");
  });

  it("enforces >=40px hit areas and accessible focus rings on Appearance controls", () => {
    render(
      <AppearanceSettingsSection flavor="glass-dark" onSetFlavor={vi.fn()} />,
    );

    const lightPreview = screen.getByRole("button", { name: "浅色玻璃" });
    expect(lightPreview).toHaveClass("focus-ring", "min-h-[40px]");
    expect(lightPreview.className).not.toContain("scale-[0.98]");

    const segmentedButtons = [
      screen.getByRole("button", { name: "中文" }),
      screen.getByRole("button", { name: "English" }),
      screen.getByRole("button", { name: "默认" }),
    ];
    for (const button of segmentedButtons) {
      expect(button).toHaveClass("min-h-[40px]");
    }

    const fontTriggers = [
      screen.getByLabelText("界面字体"),
      screen.getByLabelText("回退字体（可选）"),
    ];
    for (const trigger of fontTriggers) {
      expect(trigger).toHaveClass("min-h-[40px]");
    }

    const materialSwitch = screen.getByRole("switch", {
      name: "使用 Mica 窗口材质",
    });
    expect(materialSwitch).toHaveClass("after:min-h-[40px]", "after:min-w-[40px]");
    expect(materialSwitch.parentElement).toHaveClass("min-h-[40px]", "min-w-[40px]");
  });
});
