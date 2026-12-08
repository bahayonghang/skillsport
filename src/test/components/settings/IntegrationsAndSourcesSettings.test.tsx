import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { AiSettingsSection } from "@/components/settings/AiSettingsSection";
import { CentralUpdateCheckModeSettingsSection } from "@/components/settings/CentralUpdateCheckModeSettingsSection";
import { GitHubPatSettingsSection } from "@/components/settings/GitHubPatSettingsSection";
import { ScanDirectoriesSettingsSection } from "@/components/settings/ScanDirectoriesSettingsSection";
import type { AiSettings } from "@/stores/settingsStore";
import type { AiApiKeyState, GitHubPatState, ScanDirectory } from "@/types";

const defaultAiSettings: AiSettings = {
  provider: "glm",
  region: "cn",
  apiKey: "",
  model: "glm-4.5-flash",
  customUrl: "",
  protocol: "",
  tagConcurrency: "2",
  tagIntervalMs: "500",
  tagStopOnRateLimit: true,
};

const defaultAiApiKeyState: AiApiKeyState = {
  provider: "glm",
  configured: true,
  storageState: "stored",
  fingerprint: "sk-••••1234",
  error: null,
};

const defaultGitHubPatState: GitHubPatState = {
  configured: true,
  storageState: "stored",
  error: null,
};

const sampleScanDirectories: ScanDirectory[] = [
  {
    id: 1,
    path: "/Users/dev/workspace/project-a/.claude/skills",
    label: "Project A",
    is_builtin: false,
    is_active: true,
    added_at: "2026-01-01T00:00:00Z",
  },
  {
    id: 2,
    path: "~/.agents/skills/very/deeply/nested/universal/directory",
    label: "Universal",
    is_builtin: true,
    is_active: true,
    added_at: "2026-01-02T00:00:00Z",
  },
  {
    id: 3,
    path: "~/.claude/skills/builtin/path",
    label: "Claude Code",
    is_builtin: true,
    is_active: true,
    added_at: "2026-01-03T00:00:00Z",
  },
  {
    id: 4,
    path: "~/.codex/skills/builtin/path",
    label: "Codex",
    is_builtin: true,
    is_active: true,
    added_at: "2026-01-04T00:00:00Z",
  },
];

describe("GitHubPatSettingsSection (#68)", () => {
  it("balances credential input/actions with status guidance on wide viewports and removes transparent opacity on feedback detail", () => {
    const onInputChange = vi.fn();
    const onSave = vi.fn();
    const onClear = vi.fn();
    const onTest = vi.fn();

    const { container } = render(
      <GitHubPatSettingsSection
        githubPatState={{
          ...defaultGitHubPatState,
          error: "legacy_migration_pending",
        }}
        githubPatInput=""
        githubPatMessage={{
          type: "error",
          text: "GitHub token check failed",
          detail: "HTTP 401 Unauthorized from api.github.com",
        }}
        isLoadingGitHubPat={false}
        isSavingGitHubPat={false}
        isTestingGitHubPat={false}
        onClear={onClear}
        onInputChange={onInputChange}
        onSave={onSave}
        onTest={onTest}
      />,
    );

    // Consecutive heading level from SettingsSection
    expect(screen.getByRole("heading", { level: 2 })).toBeInTheDocument();

    // Responsive two-column split so token input does not stretch across 1200px+ panels
    const responsiveGrid = container.querySelector(".grid.grid-cols-1.xl\\:grid-cols-2");
    expect(responsiveGrid).not.toBeNull();

    const input = screen.getByLabelText("GitHub Personal Access Token");
    expect(input).toHaveAttribute("type", "password");
    expect(input).toHaveAttribute("placeholder", "••••••••••••");
    expect(responsiveGrid?.contains(input)).toBe(true);

    // Preserves write-only security hints and migration warning inside the balanced layout
    expect(
      screen.getByText(/直连 GitHub 的请求|direct GitHub requests/i),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/旧令牌迁移尚未完成|Legacy token migration is pending/i),
    ).toBeInTheDocument();

    // Feedback detail renders without transparent opacity-* dimming
    const status = screen.getByRole("status");
    const detail = within(status).getByText(
      "HTTP 401 Unauthorized from api.github.com",
    );
    expect(detail.className).not.toMatch(/\bopacity-\d+\b/);
    expect(detail.className).not.toMatch(/\/\d+\b/);
    expect(detail.className).toContain("text-muted-foreground");

    // Interactive actions remain wired
    fireEvent.click(screen.getByRole("button", { name: "清除令牌" }));
    expect(onClear).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "测试令牌" }));
    expect(onTest).toHaveBeenCalledTimes(1);

    fireEvent.change(input, { target: { value: "github_pat_abc" } });
    expect(onInputChange).toHaveBeenCalledWith("github_pat_abc");
  });
});

describe("AiSettingsSection (#68)", () => {
  it("enforces >= 40px provider selector hit areas, pairs API Key and Runtime config side-by-side on wide screens, and keeps h2 -> h3 heading hierarchy", () => {
    const onProviderChange = vi.fn();
    const onUpdateAiSettings = vi.fn();
    const onClearApiKey = vi.fn();
    const onTestConnection = vi.fn();
    const onSetShowAiTestDetails = vi.fn();

    const { container } = render(
      <AiSettingsSection
        aiSaveError={null}
        aiSaveStatus="saved"
        aiApiKeyState={{
          ...defaultAiApiKeyState,
          error: "legacy_migration_pending",
        }}
        aiSettings={defaultAiSettings}
        aiTestResult={{
          ok: false,
          code: "AUTH_FAILED",
          msg: "Invalid API key",
          details: "401 unauthorized response body",
        }}
        aiTesting={false}
        isLoadingAiSettings={false}
        lang="zh"
        resolvedUrl="https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
        showAiTestDetails={false}
        onProviderChange={onProviderChange}
        onClearApiKey={onClearApiKey}
        onSetShowAiTestDetails={onSetShowAiTestDetails}
        onTestConnection={onTestConnection}
        onUpdateAiSettings={onUpdateAiSettings}
      />,
    );

    // Heading hierarchy: h2 for section title, h3 for internal sub-groups, no h4+ skips
    expect(screen.getByRole("heading", { level: 2 })).toBeInTheDocument();
    const subheadings = screen.getAllByRole("heading", { level: 3 });
    expect(subheadings.length).toBeGreaterThanOrEqual(4);
    expect(container.querySelectorAll("h4, h5, h6")).toHaveLength(0);

    // Provider selector pills meet >= 40px hit-area floor and design-system surface tokens
    const providerGroup = screen.getByRole("group", { name: "提供商" });
    const providerButtons = within(providerGroup).getAllByRole("button");
    expect(providerButtons.length).toBeGreaterThan(1);

    const activeProvider = providerButtons.find(
      (btn) => btn.getAttribute("aria-pressed") === "true",
    );
    const inactiveProvider = providerButtons.find(
      (btn) => btn.getAttribute("aria-pressed") === "false",
    );
    expect(activeProvider).toBeDefined();
    expect(inactiveProvider).toBeDefined();

    for (const button of providerButtons) {
      expect(button.className).toContain("min-h-[40px]");
    }
    expect(activeProvider!.className).toContain("tint-primary");
    expect(activeProvider!.className).toContain("border-primary-stroke");
    expect(activeProvider!.className).toContain("text-primary-text");
    expect(inactiveProvider!.className).toContain("bg-input-surface");

    fireEvent.click(inactiveProvider!);
    expect(onProviderChange).toHaveBeenCalledTimes(1);

    // Region selector pills also meet >= 40px hit-area floor
    const regionGroup = screen.getByRole("group", { name: "区域" });
    const regionButtons = within(regionGroup).getAllByRole("button");
    for (const button of regionButtons) {
      expect(button.className).toContain("min-h-[40px]");
    }

    // API Key credentials block and Runtime configuration block sit side-by-side on wide screens
    const secretHeading = screen.getByRole("heading", {
      level: 3,
      name: "密钥保险库",
    });
    const runtimeHeading = screen.getByRole("heading", {
      level: 3,
      name: "运行路由",
    });
    const secretCard = secretHeading.closest(".rounded-inner");
    const runtimeCard = runtimeHeading.closest(".rounded-inner");
    expect(secretCard).not.toBeNull();
    expect(runtimeCard).not.toBeNull();
    expect(secretCard?.parentElement).toBe(runtimeCard?.parentElement);
    expect(secretCard?.parentElement?.className).toContain("grid-cols-1");
    expect(secretCard?.parentElement?.className).toContain("xl:grid-cols-2");

    // Write-only API key masking, fingerprint, migration warning, and clear action remain intact
    const apiKeyInput = screen.getByLabelText("API Key");
    expect(apiKeyInput).toHaveAttribute("type", "password");
    expect(apiKeyInput).toHaveAttribute("placeholder", "••••••••••••");
    expect(screen.getByText(/sk-••••1234/)).toBeInTheDocument();
    expect(
      screen.getByText(/旧 AI API Key 迁移尚未完成|Legacy API key migration/),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "清除 Key" }));
    expect(onClearApiKey).toHaveBeenCalledTimes(1);

    // Throughput controls do not nest rounded-inner inside rounded-inner
    const throughputHeading = screen.getByRole("heading", {
      level: 3,
      name: "吞吐控制",
    });
    const throughputCard = throughputHeading.closest(".rounded-inner");
    expect(throughputCard).not.toBeNull();
    expect(throughputCard?.querySelector(".rounded-inner")).toBeNull();

    // Test connection & details toggle remain accessible
    fireEvent.click(screen.getByRole("button", { name: "测试当前 Key" }));
    expect(onTestConnection).toHaveBeenCalledTimes(1);

    const detailsToggle = screen.getByRole("button", { name: "查看详情" });
    expect(detailsToggle).toHaveAttribute("aria-expanded", "false");
    expect(detailsToggle.className).toContain("min-h-[40px]");
    fireEvent.click(detailsToggle);
    expect(onSetShowAiTestDetails).toHaveBeenCalledTimes(1);
  });

  it("renders custom provider URL and protocol radio controls inside the runtime configuration card", () => {
    const onUpdateAiSettings = vi.fn();

    render(
      <AiSettingsSection
        aiSaveError={null}
        aiSaveStatus="idle"
        aiApiKeyState={{
          provider: "custom",
          configured: false,
          storageState: "missing",
          fingerprint: null,
          error: null,
        }}
        aiSettings={{
          ...defaultAiSettings,
          provider: "custom",
          customUrl: "https://api.example.com/v1",
          protocol: "openai",
        }}
        aiTestResult={null}
        aiTesting={false}
        isLoadingAiSettings={false}
        lang="zh"
        resolvedUrl="https://api.example.com/v1/chat/completions"
        showAiTestDetails={false}
        onProviderChange={vi.fn()}
        onClearApiKey={vi.fn()}
        onSetShowAiTestDetails={vi.fn()}
        onTestConnection={vi.fn()}
        onUpdateAiSettings={onUpdateAiSettings}
      />,
    );

    const customUrlInput = screen.getByLabelText("API URL");
    expect(customUrlInput).toHaveValue("https://api.example.com/v1");

    const protocolGroup = screen.getByRole("radiogroup", { name: "自定义协议" });
    const radios = within(protocolGroup).getAllByRole("radio");
    expect(radios.length).toBe(3);
    for (const radio of radios) {
      expect(radio.className).toContain("min-h-[40px]");
    }

    const anthropicRadio = within(protocolGroup).getByRole("radio", {
      name: /^Anthropic/,
    });
    expect(anthropicRadio).toHaveAttribute("aria-checked", "false");
    fireEvent.click(anthropicRadio);
    expect(onUpdateAiSettings).toHaveBeenCalledWith({ protocol: "anthropic" });
  });
});

describe("Skill Sources sections (#68)", () => {
  it("switches Central update check mode cleanly", () => {
    const onChange = vi.fn();

    render(
      <CentralUpdateCheckModeSettingsSection
        mode="regular"
        isLoading={false}
        onChange={onChange}
      />,
    );

    expect(screen.getByRole("heading", { level: 2 })).toBeInTheDocument();
    const regularBtn = screen.getByRole("button", { name: /常规检查/ });
    const syncBtn = screen.getByRole("button", { name: /增量和删减模式/ });
    expect(regularBtn).toHaveAttribute("aria-pressed", "true");
    expect(syncBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(syncBtn);
    expect(onChange).toHaveBeenCalledWith("sync");
  });

  it("replaces raw disclosure triangles with Lucide chevron icons, removes middle-dot and opacity-60 dimming, and scales built-in directories responsively without clipping paths", async () => {
    const onToggleBuiltinDirs = vi.fn();
    const onToggleDirectory = vi.fn();
    const onRemoveDirectory = vi.fn();

    const { rerender } = render(
      <ScanDirectoriesSettingsSection
        isLoadingScanDirs={false}
        removingDir={null}
        scanDirError={null}
        scanDirectories={sampleScanDirectories}
        showBuiltinDirs={false}
        onAddDirectory={vi.fn()}
        onRemoveDirectory={onRemoveDirectory}
        onToggleBuiltinDirs={onToggleBuiltinDirs}
        onToggleDirectory={onToggleDirectory}
      />,
    );

    // Built-in toggle button uses Lucide chevron SVG, >= 40px hit area, aria-expanded, and NO raw ▾/▸ glyphs
    const toggleBtn = screen.getByRole("button", { name: /内置目录/ });
    expect(toggleBtn).toHaveAttribute("aria-expanded", "false");
    expect(toggleBtn.className).toContain("min-h-[40px]");
    expect(toggleBtn.textContent).not.toMatch(/[▾▸]/);
    const collapsedControlsId = toggleBtn.getAttribute("aria-controls");
    expect(collapsedControlsId).toBeTruthy();
    const collapsedTarget = document.getElementById(collapsedControlsId!);
    expect(collapsedTarget).not.toBeNull();
    expect(collapsedTarget).toHaveAttribute("hidden");
    const chevronSvg = toggleBtn.querySelector("svg");
    expect(chevronSvg).not.toBeNull();
    expect(chevronSvg).toHaveAttribute("aria-hidden", "true");

    fireEvent.click(toggleBtn);
    expect(onToggleBuiltinDirs).toHaveBeenCalledTimes(1);

    // Re-render expanded state
    rerender(
      <ScanDirectoriesSettingsSection
        isLoadingScanDirs={false}
        removingDir={null}
        scanDirError={null}
        scanDirectories={sampleScanDirectories}
        showBuiltinDirs={true}
        onAddDirectory={vi.fn()}
        onRemoveDirectory={onRemoveDirectory}
        onToggleBuiltinDirs={onToggleBuiltinDirs}
        onToggleDirectory={onToggleDirectory}
      />,
    );

    const expandedToggleBtn = screen.getByRole("button", { name: /内置目录/ });
    expect(expandedToggleBtn).toHaveAttribute("aria-expanded", "true");
    expect(expandedToggleBtn.textContent).not.toMatch(/[▾▸]/);
    const controlsId = expandedToggleBtn.getAttribute("aria-controls");
    expect(controlsId).toBeTruthy();

    const builtinGrid = document.getElementById(controlsId!);
    expect(builtinGrid).not.toBeNull();
    expect(builtinGrid!.className).toContain("grid-cols-1");
    expect(builtinGrid!.className).toContain("md:grid-cols-2");
    expect(builtinGrid!.className).toContain("xl:grid-cols-3");

    // Path renders without truncate clipping
    const longPathNode = within(builtinGrid!).getByText(
      "~/.agents/skills/very/deeply/nested/universal/directory",
    );
    expect(longPathNode.className).not.toContain("truncate");
    expect(longPathNode.className).toContain("font-mono");

    // Directory label renders cleanly without middle-dot concatenation or opacity-60 dimming
    const universalLabel = within(builtinGrid!).getByText("Universal");
    expect(universalLabel.textContent).not.toContain("·");
    expect(universalLabel.className).not.toMatch(/\bopacity-\d+\b/);
    const badgeWrapper = universalLabel.closest('[data-slot="badge"]');
    if (badgeWrapper) {
      expect(badgeWrapper.className).not.toMatch(/\bopacity-\d+\b/);
      expect(badgeWrapper.className).toContain("text-muted-foreground");
    } else {
      expect(universalLabel.className).toContain("text-muted-foreground");
    }

    // Custom directory switch & inline remove still work
    const customSwitch = screen.getByLabelText(
      "启用 /Users/dev/workspace/project-a/.claude/skills",
    );
    fireEvent.click(customSwitch);
    expect(onToggleDirectory).toHaveBeenCalledWith(
      "/Users/dev/workspace/project-a/.claude/skills",
      false,
    );

    fireEvent.click(
      screen.getByRole("button", {
        name: "删除目录 /Users/dev/workspace/project-a/.claude/skills",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "确认删除" }));
    await waitFor(() => {
      expect(onRemoveDirectory).toHaveBeenCalledWith(
        "/Users/dev/workspace/project-a/.claude/skills",
      );
      expect(screen.queryByRole("button", { name: "确认删除" })).toBeNull();
    });
  });
});
