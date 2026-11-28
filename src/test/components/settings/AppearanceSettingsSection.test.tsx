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
      if (command === "list_system_font_families") return [];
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

  it("renders unified top-header L2 glass cards with consecutive h2/h3 headings and no nested glass panels", () => {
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

    const displayHeading = within(typographyRegion).getByRole("heading", {
      name: "标题字体",
      level: 3,
    });
    const bodyHeading = within(typographyRegion).getByRole("heading", {
      name: "正文字体",
      level: 3,
    });
    expect(displayHeading).toHaveClass("font-heading");
    expect(bodyHeading).toHaveClass("font-heading");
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

  it("keeps Typography full-width with independent Light/Dark font mode editing, overflow guards, and custom family support", async () => {
    const onSetFlavor = vi.fn();
    render(
      <AppearanceSettingsSection
        flavor="glass-dark"
        onSetFlavor={onSetFlavor}
      />,
    );

    const typographyRegion = screen.getByRole("region", { name: "字体" });
    const darkModeButton = within(typographyRegion).getByRole("button", {
      name: /暗色.*当前/,
    });
    const lightModeButton = within(typographyRegion).getByRole("button", {
      name: /^亮色$/,
    });

    expect(darkModeButton).toHaveAttribute("aria-pressed", "true");
    expect(lightModeButton).toHaveAttribute("aria-pressed", "false");

    const displayGroup = within(typographyRegion).getByRole("group", {
      name: "标题字体选项",
    });
    const bodyGroup = within(typographyRegion).getByRole("group", {
      name: "正文字体选项",
    });

    const rolesGrid = displayGroup.parentElement;
    expect(rolesGrid).toBe(bodyGroup.parentElement);
    expect(rolesGrid).toHaveClass("grid", "xl:grid-cols-2");

    const displayPickerGrid = within(displayGroup)
      .getByLabelText("标题字体")
      .closest(".grid");
    const bodyPickerGrid = within(bodyGroup)
      .getByLabelText("正文字体")
      .closest(".grid");
    expect(displayPickerGrid?.className).toContain("minmax(min(14rem,100%),1fr)");
    expect(bodyPickerGrid?.className).toContain("minmax(min(14rem,100%),1fr)");

    fireEvent.click(lightModeButton);
    expect(lightModeButton).toHaveAttribute("aria-pressed", "true");
    expect(darkModeButton).toHaveAttribute("aria-pressed", "false");
    expect(onSetFlavor).not.toHaveBeenCalled();

    await chooseSelectOption(
      within(displayGroup).getByLabelText("标题字体"),
      "Instrument Serif",
    );
    await useTypedFontFamily(
      within(bodyGroup).getByLabelText("正文字体"),
      "IBM Plex Sans",
    );

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "display_font_light_v2",
        value: "serif",
      });
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "body_font_light_v2",
        value: "custom",
      });
      expect(invoke).toHaveBeenCalledWith("set_setting", {
        key: "body_font_custom_light_v2",
        value: "IBM Plex Sans",
      });
    });
    expect(onSetFlavor).not.toHaveBeenCalled();
    expect(
      (
        within(displayGroup).getByText("SkillPort 技能管理")
          .parentElement as HTMLElement
      ).style.fontFamily,
    ).toContain("Instrument Serif");
    expect(
      (
        within(bodyGroup).getByText("SkillPort 技能管理")
          .parentElement as HTMLElement
      ).style.fontFamily,
    ).toContain("IBM Plex Sans");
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
      screen.getByRole("button", { name: /暗色.*当前/ }),
    ];
    for (const button of segmentedButtons) {
      expect(button).toHaveClass("min-h-[40px]");
    }

    const fontTriggers = [
      screen.getByLabelText("标题字体"),
      screen.getByLabelText("标题中文 fallback"),
      screen.getByLabelText("正文字体"),
      screen.getByLabelText("正文中文 fallback"),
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
