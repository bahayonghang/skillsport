import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, useLocation } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { UpdateCenterDialog } from "@/components/central/UpdateCenterDialog";
import { useCentralSkillsStore } from "@/stores/centralSkillsStore";
import { usePlatformStore } from "@/stores/platformStore";
import { useTargetStore } from "@/stores/targetStore";
import { useUpdateCenterStore } from "@/stores/updateCenterStore";
import type { SkillUpdateInventory } from "@/types/skillUpdateInventory";

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
  },
}));

const initialUpdateCenterState = useUpdateCenterStore.getState();
const initialCentralSkillsState = useCentralSkillsStore.getState();
const initialTargetState = useTargetStore.getState();
const initialPlatformState = usePlatformStore.getState();

function LocationProbe() {
  const location = useLocation();
  return (
    <div>
      <span data-testid="location-pathname">{location.pathname}</span>
      <span data-testid="location-hash">{location.hash}</span>
    </div>
  );
}

function failedTokenInventory(): SkillUpdateInventory {
  return {
    updatable: [],
    remoteAdded: [],
    remoteMissing: [],
    unsupported: [],
    platformDuplicates: [],
    deletedPlatformCopies: [],
    orphans: [],
    failedRepositories: [
      {
        repositoryId: "repo-private",
        error: "GitHub denied the authenticated request.",
        errorCode: "github_import.configured_token_failed",
        diagnosticCategory: "github_import.configured_token_failed",
        retry: "retryable",
      },
    ],
    generatedAt: "2026-08-14T00:00:00.000Z",
  };
}

function seedStoresForFailedTokenTab() {
  usePlatformStore.setState({
    ...initialPlatformState,
    refreshCounts: vi.fn().mockResolvedValue(undefined),
  });
  useTargetStore.setState({
    ...initialTargetState,
    activeTarget: {
      id: "local",
      kind: "local",
      label: "Local",
      isActive: true,
    },
  });
  useCentralSkillsStore.setState({
    ...initialCentralSkillsState,
    skills: [],
    agents: [],
    repositories: [],
  });
  useUpdateCenterStore.setState({
    ...initialUpdateCenterState,
    inventory: failedTokenInventory(),
    isDialogOpen: true,
    activeTab: "failed",
    refreshContext: { repositoryIds: [], skillIds: [], agentIds: [] },
    refreshMode: "regular",
  });
}

describe("UpdateCenterDialog failed GitHub token settings navigation", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.clearAllMocks();
    useUpdateCenterStore.setState(initialUpdateCenterState, true);
    useCentralSkillsStore.setState(initialCentralSkillsState, true);
    useTargetStore.setState(initialTargetState, true);
    usePlatformStore.setState(initialPlatformState, true);
  });

  it("closes the dialog and navigates to /settings/integrations#github-pat-section", async () => {
    seedStoresForFailedTokenTab();

    render(
      <MemoryRouter initialEntries={["/central"]}>
        <LocationProbe />
        <UpdateCenterDialog />
      </MemoryRouter>,
    );

    expect(screen.getByTestId("location-pathname")).toHaveTextContent(
      "/central",
    );
    expect(useUpdateCenterStore.getState().isDialogOpen).toBe(true);

    await userEvent.click(
      screen.getByRole("button", { name: "打开 GitHub 令牌设置" }),
    );

    expect(useUpdateCenterStore.getState().isDialogOpen).toBe(false);
    expect(screen.getByTestId("location-pathname")).toHaveTextContent(
      "/settings/integrations",
    );
    expect(screen.getByTestId("location-hash")).toHaveTextContent(
      "#github-pat-section",
    );
  });

  it("still renders safely outside a Router context", () => {
    seedStoresForFailedTokenTab();

    expect(() => render(<UpdateCenterDialog />)).not.toThrow();
    expect(
      screen.getByRole("button", { name: "打开 GitHub 令牌设置" }),
    ).toBeInTheDocument();
  });
});
