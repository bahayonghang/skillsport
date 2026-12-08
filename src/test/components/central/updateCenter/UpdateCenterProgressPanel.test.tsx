import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { UpdateCenterDialog } from "@/components/central/UpdateCenterDialog";
import { UpdateCenterProgressPanel } from "@/components/central/updateCenter/UpdateCenterProgressPanel";
import { useCentralSkillsStore } from "@/stores/centralSkillsStore";
import { usePlatformStore } from "@/stores/platformStore";
import { useUpdateCenterStore } from "@/stores/updateCenterStore";
import type {
  SkillUpdateInventory,
  UpdateCenterJobProgressPayload,
} from "@/types/skillUpdateInventory";

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
  },
}));

const initialUpdateCenterState = useUpdateCenterStore.getState();
const initialCentralSkillsState = useCentralSkillsStore.getState();
const initialPlatformState = usePlatformStore.getState();

function makeJob(
  overrides: Partial<UpdateCenterJobProgressPayload> = {},
): UpdateCenterJobProgressPayload {
  return {
    jobId: "job-1",
    kind: "apply",
    status: "running",
    phase: "staging_updates",
    stepIndex: 2,
    stepTotal: 3,
    completed: 3,
    total: 8,
    succeeded: 3,
    failed: 0,
    skipped: 0,
    currentItem: "claude-context-improver",
    batchIndex: 1,
    batchTotal: 2,
    subCompleted: null,
    subTotal: null,
    ...overrides,
  };
}

function sampleInventory(): SkillUpdateInventory {
  return {
    updatable: [
      {
        state: {
          skill_id: "skill-a",
          source_type: "github",
          source_url: "https://github.com/owner/repo",
          source_path: "skills/skill-a",
          status: "update_available",
        },
        repositoryId: "owner/repo",
      },
    ],
    remoteAdded: [],
    remoteMissing: [],
    platformDuplicates: [],
    deletedPlatformCopies: [],
    orphans: [],
    failedRepositories: [],
    generatedAt: "2026-12-02T00:00:00.000Z",
  };
}

describe("UpdateCenterProgressPanel", () => {
  it("renders determinate progress bar, current step, target item, batch info, and counts", () => {
    render(
      <UpdateCenterProgressPanel
        activeJob={makeJob()}
        refreshProgress={null}
        isRefreshing={false}
        retryingCount={0}
        lastResult={null}
        onDismissResult={vi.fn()}
      />,
    );

    expect(screen.getByTestId("update-center-progress-headline")).toHaveTextContent(
      "步骤 2/3 · 正在暂存技能文件…",
    );
    expect(screen.getByTestId("update-center-progress-detail")).toHaveTextContent(
      "claude-context-improver · 第 1/2 批",
    );
    expect(screen.getByTestId("update-center-progress-count")).toHaveTextContent(
      "3 / 8（38%）",
    );

    const bar = screen.getByRole("progressbar");
    expect(bar).toHaveAttribute("aria-valuemin", "0");
    expect(bar).toHaveAttribute("aria-valuemax", "8");
    expect(bar).toHaveAttribute("aria-valuenow", "3");
  });

  it("renders indeterminate progress bar without aria-valuenow when total is zero", () => {
    render(
      <UpdateCenterProgressPanel
        activeJob={makeJob({
          kind: "force_mirror",
          phase: "downloading_snapshots",
          stepIndex: 1,
          stepTotal: 2,
          completed: 0,
          total: 0,
          currentItem: "owner/repo",
          batchIndex: null,
          batchTotal: null,
        })}
        refreshProgress={null}
        isRefreshing={false}
        retryingCount={0}
        lastResult={null}
        onDismissResult={vi.fn()}
      />,
    );

    const bar = screen.getByRole("progressbar");
    expect(bar).not.toHaveAttribute("aria-valuenow");
    expect(bar).not.toHaveAttribute("aria-valuemax");
    expect(screen.getByTestId("update-center-progress-detail")).toHaveTextContent(
      "owner/repo",
    );
  });

  it("renders active Refresh/Retry repository progress inside the unified panel", () => {
    render(
      <UpdateCenterProgressPanel
        activeJob={null}
        refreshProgress={{
          operationId: "op-1",
          phase: "checking",
          total: 4,
          completed: 1,
          activeRepositories: [
            { key: "openai/skills/main", name: "openai/skills" },
            { key: "anthropics/skills/main", name: "anthropics/skills" },
          ],
        }}
        isRefreshing={true}
        retryingCount={0}
        lastResult={null}
        onDismissResult={vi.fn()}
      />,
    );

    expect(
      screen.getByTestId("update-center-refresh-progress-panel"),
    ).toBeTruthy();
    expect(screen.getByText("openai/skills")).toBeTruthy();
    expect(screen.getByText("anthropics/skills")).toBeTruthy();
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "1");
  });

  it("renders full expandable failure list for partial failure and allows dismissal", () => {
    const onDismiss = vi.fn();
    render(
      <UpdateCenterProgressPanel
        activeJob={null}
        refreshProgress={null}
        isRefreshing={false}
        retryingCount={0}
        lastResult={{
          kind: "apply",
          status: "partial",
          succeeded: 2,
          failed: 4,
          skipped: 0,
          cancelled: false,
          failures: [
            { identifier: "skill-1", errorCode: "central_updates.item_failure" },
            { identifier: "skill-2", errorCode: "central_updates.item_failure" },
            { identifier: "skill-3", errorCode: "central_updates.item_failure" },
            { identifier: "skill-4", errorCode: "central_updates.item_failure" },
          ],
        }}
        onDismissResult={onDismiss}
      />,
    );

    expect(screen.getByTestId("update-center-result-banner")).toHaveTextContent(
      "已部分完成：成功 2 项，失败 4 项。",
    );
    expect(screen.getByText("查看失败明细（4）")).toBeTruthy();
    expect(screen.getByText(/skill-4/)).toBeTruthy();

    fireEvent.click(screen.getByTestId("update-center-dismiss-result"));
    expect(onDismiss).toHaveBeenCalledOnce();
  });
});

describe("UpdateCenterDialog execution lock, cancel, and background sync", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.clearAllMocks();
    delete (window as unknown as Record<string, unknown>).__TAURI__;
    useUpdateCenterStore.setState(initialUpdateCenterState, true);
    useCentralSkillsStore.setState(initialCentralSkillsState, true);
    usePlatformStore.setState(initialPlatformState, true);
  });

  it("locks close button while applying and turns Cancel into a live stop button", async () => {
    const cancelActiveJob = vi.fn().mockResolvedValue(undefined);
    const closeDialog = vi.fn();
    useCentralSkillsStore.setState({ skills: [], repositories: [] });
    useUpdateCenterStore.setState({
      ...initialUpdateCenterState,
      inventory: sampleInventory(),
      isDialogOpen: true,
      isApplying: true,
      activeJob: makeJob(),
      cancelActiveJob,
      closeDialog,
    });

    render(<UpdateCenterDialog />);
    const dialog = await screen.findByRole("dialog");

    expect(within(dialog).queryByRole("button", { name: "关闭" })).toBeNull();
    expect(within(dialog).getByTestId("update-center-progress-panel")).toBeTruthy();

    const stopButton = within(dialog).getByTestId("update-center-cancel-run");
    expect(stopButton).toHaveTextContent("取消执行");
    expect(stopButton).toBeEnabled();
    fireEvent.click(stopButton);
    await waitFor(() => expect(cancelActiveJob).toHaveBeenCalledOnce());
    expect(closeDialog).not.toHaveBeenCalled();
  });

  it("keeps dialog closeable while Refresh is running and shows refresh progress panel", async () => {
    useCentralSkillsStore.setState({ skills: [], repositories: [] });
    useUpdateCenterStore.setState({
      ...initialUpdateCenterState,
      inventory: sampleInventory(),
      isDialogOpen: true,
      isRefreshing: true,
      refreshProgress: {
        operationId: "op-refresh",
        phase: "checking",
        total: 2,
        completed: 1,
        activeRepositories: [{ key: "owner/repo/main", name: "owner/repo" }],
      },
    });

    render(<UpdateCenterDialog />);
    const dialog = await screen.findByRole("dialog");

    expect(within(dialog).getByRole("button", { name: "关闭" })).toBeTruthy();
    expect(
      within(dialog).getByTestId("update-center-refresh-progress-panel"),
    ).toBeTruthy();
  });

  it("triggers best-effort background central skills and platform counts sync in Tauri runtime", async () => {
    Object.defineProperty(window, "__TAURI__", {
      value: {},
      configurable: true,
    });
    const loadCentralSkills = vi.fn().mockResolvedValue(undefined);
    const refreshCounts = vi.fn().mockResolvedValue(undefined);
    const apply = vi.fn().mockResolvedValue({
      updatedSkillIds: ["skill-a"],
      keptMissingSkillIds: [],
      deletedSkillIds: [],
      importedSkillIds: [],
      skippedAdditions: [],
      unskippedAdditions: [],
      removedPlatformDuplicatePaths: [],
      removedDeletedPlatformCopyPaths: [],
      failures: [],
      cancelled: false,
    });
    useCentralSkillsStore.setState({
      skills: [],
      repositories: [],
      loadCentralSkills,
    });
    usePlatformStore.setState({ refreshCounts });
    useUpdateCenterStore.setState({
      ...initialUpdateCenterState,
      inventory: sampleInventory(),
      isDialogOpen: true,
      activeTab: "updatable",
      apply: apply as unknown as typeof initialUpdateCenterState.apply,
    });

    render(<UpdateCenterDialog />);
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "应用已选项 (1)" }));

    await waitFor(() => expect(loadCentralSkills).toHaveBeenCalledWith({ throwOnError: true }));
    await waitFor(() => expect(refreshCounts).toHaveBeenCalledOnce());
  });
});
