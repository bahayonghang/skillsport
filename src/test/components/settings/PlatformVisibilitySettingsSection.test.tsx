import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import type { TFunction } from "i18next";

import { PlatformVisibilitySettingsSection } from "@/components/settings/PlatformVisibilitySettingsSection";
import { getPlatformVisibilityGroups } from "@/pages/settingsViewModel";
import type { AgentWithStatus } from "@/types";

function makeAgent(
  id: string,
  displayName: string,
  globalSkillsDir: string,
  isEnabled: boolean,
): AgentWithStatus {
  return {
    id,
    display_name: displayName,
    category: "coding",
    global_skills_dir: globalSkillsDir,
    project_skills_dir: undefined,
    is_detected: true,
    is_builtin: true,
    is_enabled: isEnabled,
  };
}

const fullUniversalAndCodingAgents: AgentWithStatus[] = [
  makeAgent("claude-code", "Claude Code", "~/.claude/skills/", true),
  makeAgent("amp", "Amp", "~/.agents/skills/", false),
  makeAgent("antigravity", "Antigravity", "~/.agents/skills/", true),
  makeAgent("cline", "Cline", "~/.agents/skills/", false),
  makeAgent("codex", "Codex CLI", "~/.agents/skills/", true),
  makeAgent("cursor", "Cursor", "~/.agents/skills/", false),
  makeAgent("deep-agents", "Deep Agents", "~/.agents/skills/", false),
  makeAgent("firebender", "Firebender", "~/.agents/skills/", false),
  makeAgent("copilot", "GitHub Copilot", "~/.agents/skills/", false),
  makeAgent("kimi-code-cli", "Kimi Code CLI", "~/.agents/skills/", false),
  makeAgent("opencode", "OpenCode", "~/.agents/skills/", true),
  makeAgent("warp", "Warp", "~/.agents/skills/", false),
  makeAgent("gemini-cli", "Gemini CLI (legacy)", "~/.gemini/skills/", false),
  {
    id: "central",
    display_name: "Central Skills",
    category: "central",
    global_skills_dir: "~/.skillsmanage/skills/",
    is_detected: true,
    is_builtin: true,
    is_enabled: true,
  },
];

describe("PlatformVisibilitySettingsSection", () => {
  it("lists Antigravity inside the 11-member global Universal card and not as a standalone coding platform", () => {
    const t = ((key: string) => key) as TFunction;
    const groups = getPlatformVisibilityGroups({
      agents: fullUniversalAndCodingAgents,
      categoryVisibility: { coding: true, lobster: false },
      normalizedQuery: "",
      t,
    });

    const codingGroup = groups.find((group) => group.category === "coding");
    expect(codingGroup).toBeDefined();
    expect(codingGroup!.agents.map((target) => target.id)).toEqual([
      "universal-agents",
      "claude-code",
      "gemini-cli",
    ]);

    render(
      <PlatformVisibilitySettingsSection
        groups={groups}
        isSearchActive={false}
        normalizedQuery=""
        query=""
        onQueryChange={vi.fn()}
        onToggleCategory={vi.fn()}
        onTogglePlatform={vi.fn()}
      />,
    );

    expect(screen.getByText("3 / 11 个工具")).toBeInTheDocument();
    const universalSwitch = screen.getByLabelText("切换平台 Universal 的显示");
    const universalCard = universalSwitch.closest(".rounded-control");
    expect(universalCard).not.toBeNull();
    expect(
      within(universalCard as HTMLElement).getByText("Antigravity", {
        selector: "div",
      }),
    ).toBeInTheDocument();
    expect(
      within(universalCard as HTMLElement).getByLabelText("切换平台 Antigravity 的显示"),
    ).toBeChecked();
    expect(
      screen.getAllByLabelText("切换平台 Antigravity 的显示"),
    ).toHaveLength(1);
    expect(screen.getByText("Gemini CLI (legacy)", { selector: "div" })).toBeInTheDocument();
  });

  it("constrains search width and lays out non-universal rows in a multi-column grid while Universal spans full width", () => {
    const t = ((key: string) =>
      key === "sidebar.categoryCoding" ? "编程类" : key) as TFunction;
    const groups = getPlatformVisibilityGroups({
      agents: fullUniversalAndCodingAgents,
      categoryVisibility: { coding: true, lobster: false },
      normalizedQuery: "",
      t,
    });
    const onQueryChange = vi.fn();
    const onTogglePlatform = vi.fn();

    const { container } = render(
      <PlatformVisibilitySettingsSection
        groups={groups}
        isSearchActive={false}
        normalizedQuery=""
        query=""
        onQueryChange={onQueryChange}
        onToggleCategory={vi.fn()}
        onTogglePlatform={onTogglePlatform}
      />,
    );

    expect(
      screen.getByRole("heading", { level: 2, name: "平台可见性" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 3, name: "编程类" }),
    ).toBeInTheDocument();

    const searchInput = screen.getByLabelText("搜索平台");
    expect(searchInput.parentElement).toHaveClass("max-w-md");
    fireEvent.change(searchInput, { target: { value: "claude" } });
    expect(onQueryChange).toHaveBeenCalledWith("claude");

    const detailsContainer = container.querySelector(
      "#platform-visibility-coding-details",
    );
    expect(detailsContainer).not.toBeNull();
    expect(detailsContainer).toHaveClass(
      "grid",
      "grid-cols-1",
      "md:grid-cols-2",
      "xl:grid-cols-3",
    );

    const universalCard = screen
      .getByLabelText("切换平台 Universal 的显示")
      .closest(".rounded-control");
    expect(universalCard).not.toBeNull();
    expect(universalCard).toHaveClass("col-span-full");

    const antigravityRow = within(universalCard as HTMLElement)
      .getByLabelText("切换平台 Antigravity 的显示")
      .closest('[data-universal-member="antigravity"]');
    expect(antigravityRow).not.toBeNull();
    expect(universalCard!.querySelector(".rounded-control")).toBeNull();
    expect(antigravityRow?.parentElement).toHaveClass(
      "grid",
      "grid-cols-1",
      "md:grid-cols-2",
      "xl:grid-cols-3",
    );

    const claudeSwitch = screen.getByLabelText("切换平台 Claude Code 的显示");
    const claudeCard = claudeSwitch.closest(".rounded-control");
    expect(claudeCard).not.toBeNull();
    expect(claudeCard).not.toHaveClass("col-span-full");
    expect(claudeCard?.parentElement).toBe(detailsContainer);

    fireEvent.click(claudeSwitch);
    expect(onTogglePlatform).toHaveBeenCalledWith("claude-code", false);
  });

  it("enforces >= 40x40px hit areas and focus rings on group expand/collapse controls while preserving search expansion", () => {
    const t = ((key: string) =>
      key === "sidebar.categoryCoding" ? "编程类" : key) as TFunction;
    const baseGroups = getPlatformVisibilityGroups({
      agents: fullUniversalAndCodingAgents,
      categoryVisibility: { coding: true, lobster: false },
      normalizedQuery: "",
      t,
    });

    const { rerender } = render(
      <PlatformVisibilitySettingsSection
        groups={baseGroups}
        isSearchActive={false}
        normalizedQuery=""
        query=""
        onQueryChange={vi.fn()}
        onToggleCategory={vi.fn()}
        onTogglePlatform={vi.fn()}
      />,
    );

    const iconToggle = screen.getByRole("button", {
      name: "收起 编程类 分组的平台详情",
    });
    const codingGroupCard = iconToggle.closest(".rounded-inner");
    expect(codingGroupCard).not.toBeNull();
    const textToggle = within(codingGroupCard as HTMLElement).getByRole(
      "button",
      { name: "收起详情" },
    );

    for (const control of [iconToggle, textToggle]) {
      expect(control).toHaveClass("focus-ring", "min-h-[40px]", "min-w-[40px]");
      expect(control).toHaveAttribute("aria-expanded", "true");
      expect(control).toHaveAttribute(
        "aria-controls",
        "platform-visibility-coding-details",
      );
    }

    fireEvent.click(iconToggle);
    expect(
      screen.getByRole("button", { name: "展开 编程类 分组的平台详情" }),
    ).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByLabelText("切换平台 Claude Code 的显示")).toBeNull();

    const filteredGroups = getPlatformVisibilityGroups({
      agents: fullUniversalAndCodingAgents,
      categoryVisibility: { coding: true, lobster: false },
      normalizedQuery: "antigravity",
      t,
    });
    rerender(
      <PlatformVisibilitySettingsSection
        groups={filteredGroups}
        isSearchActive={true}
        normalizedQuery="antigravity"
        query="antigravity"
        onQueryChange={vi.fn()}
        onToggleCategory={vi.fn()}
        onTogglePlatform={vi.fn()}
      />,
    );

    expect(
      screen.getByLabelText("切换平台 Antigravity 的显示"),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText("切换平台 Cursor 的显示")).toBeNull();
  });
});
