import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  vi,
  type Mock,
} from "vitest";

vi.unmock("react-i18next");

import i18n from "@/i18n";
import { UpdateCenterTabContent } from "@/components/central/updateCenter/UpdateCenterTabContent";
import { emptyDecisionState } from "@/components/central/updateCenter/decisionAggregation";
import type {
  FailedRepository,
  SkillRefreshMode,
  SkillUpdateInventory,
} from "@/types/skillUpdateInventory";

const initialLanguage = i18n.resolvedLanguage ?? i18n.language ?? "zh";

function inventoryWith(
  failedRepositories: FailedRepository[],
): SkillUpdateInventory {
  return {
    updatable: [],
    remoteAdded: [],
    remoteMissing: [],
    unsupported: [],
    platformDuplicates: [],
    deletedPlatformCopies: [],
    orphans: [],
    failedRepositories,
    generatedAt: "2026-08-05T00:00:00Z",
  };
}

type RetryHandler = (repositoryIds: string[], mode?: SkillRefreshMode) => void;

function renderFailedTab(
  inventory: SkillUpdateInventory,
  overrides: {
    retryRepositories?: Mock<RetryHandler>;
    openGitHubTokenSettings?: Mock<() => void>;
    retryingRepositoryIds?: string[];
    actionsDisabled?: boolean;
  } = {},
) {
  const retryRepositories =
    overrides.retryRepositories ?? vi.fn<RetryHandler>();
  const openGitHubTokenSettings =
    overrides.openGitHubTokenSettings ?? vi.fn<() => void>();
  const view = render(
    <UpdateCenterTabContent
      tab="failed"
      inventory={inventory}
      decisions={emptyDecisionState()}
      handlers={{
        updateUpdatable: vi.fn(),
        toggleAllUpdatable: vi.fn(),
        updateAdded: vi.fn(),
        updateMissing: vi.fn(),
        updateDuplicates: vi.fn(),
        updateDeletedPlatformCopies: vi.fn(),
        retryRepositories,
        openGitHubTokenSettings,
      }}
      existingSkillSources={new Map()}
      repositorySources={new Map()}
      retryingRepositoryIds={overrides.retryingRepositoryIds ?? []}
      actionsDisabled={overrides.actionsDisabled ?? false}
    />,
  );
  return { ...view, retryRepositories, openGitHubTokenSettings };
}

const snapshotFailure: FailedRepository = {
  repositoryId: "repo-a",
  error: "This repository could not be checked.",
  errorCode: "central_updates.repository_check_failed",
  retry: "retryable",
};

const decisionFailure: FailedRepository = {
  repositoryId: "repo-b",
  error: "The tracked source path no longer contains a skill.",
  errorCode: "central_updates.skill_source_missing",
  retry: "decision_required",
};

describe("Update Center failed tab", () => {
  beforeEach(async () => {
    await act(async () => {
      await i18n.changeLanguage("zh");
    });
  });

  afterEach(async () => {
    cleanup();
    await act(async () => {
      await i18n.changeLanguage(initialLanguage);
    });
  });

  it("retries a single repository without a mode override", async () => {
    const { retryRepositories } = renderFailedTab(
      inventoryWith([snapshotFailure]),
    );

    await userEvent.click(screen.getByRole("button", { name: "重试" }));

    expect(retryRepositories).toHaveBeenCalledWith(["repo-a"], undefined);
  });

  it("re-checks a decision-required row in incremental mode", async () => {
    const { retryRepositories } = renderFailedTab(
      inventoryWith([decisionFailure]),
    );

    await userEvent.click(
      screen.getByRole("button", { name: "用增量和删减模式重查" }),
    );

    expect(retryRepositories).toHaveBeenCalledWith(["repo-b"], "sync");
  });

  it("counts only retryable rows in the batch action", async () => {
    const { retryRepositories } = renderFailedTab(
      inventoryWith([snapshotFailure, decisionFailure]),
    );

    const batch = screen.getByRole("button", { name: "重试全部失败项（1）" });
    await userEvent.click(batch);

    expect(retryRepositories).toHaveBeenCalledWith(["repo-a"]);
  });

  it("disables the batch action when nothing is retryable", () => {
    renderFailedTab(inventoryWith([decisionFailure]));

    expect(
      screen.getByRole("button", { name: "重试全部失败项（0）" }),
    ).toBeDisabled();
  });

  it("offers no action for rows stored before the classification existed", () => {
    renderFailedTab(
      inventoryWith([
        {
          repositoryId: "repo-c",
          error: "This repository could not be checked.",
          errorCode: "central_updates.repository_check_failed",
        },
      ]),
    );

    expect(screen.queryByRole("button", { name: "重试" })).toBeNull();
    expect(
      screen.getByRole("button", { name: "重试全部失败项（0）" }),
    ).toBeDisabled();
  });

  it("disables the row action while its retry is in flight", () => {
    renderFailedTab(inventoryWith([snapshotFailure]), {
      retryingRepositoryIds: ["repo-a"],
    });

    expect(screen.getByRole("button", { name: "重试" })).toBeDisabled();
  });

  it("disables every action while another update job runs", () => {
    renderFailedTab(inventoryWith([snapshotFailure]), {
      actionsDisabled: true,
    });

    expect(screen.getByRole("button", { name: "重试" })).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "重试全部失败项（1）" }),
    ).toBeDisabled();
  });

  it("shows the localized reason instead of the backend sentence", () => {
    renderFailedTab(inventoryWith([decisionFailure]));

    expect(
      screen.getByText(
        "该技能记录的源路径已不存在，且未能唯一定位到新位置。用增量和删减模式重查后可选择保留或删除。",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/tracked source path no longer/i),
    ).not.toBeInTheDocument();
  });

  it.each([
    {
      language: "en" as const,
      expectedArchiveTimeout:
        "Downloading the repository archive timed out. The repository may be large or the connection may be slow — try again.",
      expectedArchiveResponseBody:
        "The repository archive download was interrupted mid-transfer. Try again.",
      expectedGenericTransport:
        "GitHub could not be reached. Check the network connection, then try again.",
      expectedConfiguredToken:
        "GitHub denied the authenticated request. Check that the token owner can read this repository and that the token has the required permissions.",
    },
    {
      language: "zh" as const,
      expectedArchiveTimeout:
        "下载仓库压缩包超时。仓库体积较大或网络连接较慢，请重试。",
      expectedArchiveResponseBody: "仓库压缩包在传输过程中意外中断，请重试。",
      expectedGenericTransport: "无法连接 GitHub。请检查网络后重试。",
      expectedConfiguredToken:
        "GitHub 拒绝了已认证请求。请确认令牌所属账号可以读取该仓库，并且令牌具备所需权限。",
    },
  ])(
    "renders distinct diagnostic reasons in $language and degrades legacy transport rows cleanly",
    async ({
      language,
      expectedArchiveTimeout,
      expectedArchiveResponseBody,
      expectedGenericTransport,
      expectedConfiguredToken,
    }) => {
      await i18n.changeLanguage(language);

      const archiveTimeoutRow: FailedRepository = {
        repositoryId: "repo-timeout",
        error: "Raw fallback sentence",
        errorCode: "github_import.transport_failed",
        diagnosticCategory: "github_import.archive_timeout",
        retry: "retryable",
      };
      const archiveBodyRow: FailedRepository = {
        repositoryId: "repo-body",
        error: "Raw fallback sentence",
        errorCode: "github_import.transport_failed",
        diagnosticCategory: "github_import.archive_response_body",
        retry: "retryable",
      };
      const genericTransportRow: FailedRepository = {
        repositoryId: "repo-generic",
        error: "Raw fallback sentence",
        errorCode: "github_import.transport_failed",
        diagnosticCategory: "github_import.transport_failed",
        retry: "retryable",
      };
      const legacyTransportRow: FailedRepository = {
        repositoryId: "repo-legacy",
        error: "Raw fallback sentence",
        errorCode: "github_import.transport_failed",
        retry: "retryable",
      };
      const tokenFailureRow: FailedRepository = {
        repositoryId: "repo-token",
        error: "Raw fallback sentence",
        errorCode: "github_import.configured_token_failed",
        diagnosticCategory: "github_import.configured_token_failed",
        retry: "retryable",
      };

      renderFailedTab(
        inventoryWith([
          archiveTimeoutRow,
          archiveBodyRow,
          genericTransportRow,
          legacyTransportRow,
          tokenFailureRow,
        ]),
      );

      expect(screen.getByText(expectedArchiveTimeout)).toBeInTheDocument();
      expect(screen.getByText(expectedArchiveResponseBody)).toBeInTheDocument();
      expect(screen.getAllByText(expectedGenericTransport)).toHaveLength(2);
      expect(screen.getByText(expectedConfiguredToken)).toBeInTheDocument();
    },
  );

  it("renders Open GitHub Token Settings alongside Retry only for configured_token_failed rows", async () => {
    const tokenFailure: FailedRepository = {
      repositoryId: "repo-auth",
      error: "GitHub denied the authenticated request.",
      errorCode: "github_import.configured_token_failed",
      diagnosticCategory: "github_import.configured_token_failed",
      retry: "retryable",
    };
    const transportFailure: FailedRepository = {
      repositoryId: "repo-net",
      error: "GitHub could not be reached.",
      errorCode: "github_import.transport_failed",
      diagnosticCategory: "github_import.archive_timeout",
      retry: "retryable",
    };

    const { retryRepositories, openGitHubTokenSettings, unmount } =
      renderFailedTab(
        inventoryWith([tokenFailure, transportFailure, snapshotFailure, decisionFailure]),
      );

    const settingsButtons = screen.getAllByRole("button", {
      name: "打开 GitHub 令牌设置",
    });
    expect(settingsButtons).toHaveLength(1);

    await userEvent.click(settingsButtons[0]);
    expect(openGitHubTokenSettings).toHaveBeenCalledTimes(1);

    const retryButtons = screen.getAllByRole("button", { name: "重试" });
    await userEvent.click(retryButtons[0]);
    expect(retryRepositories).toHaveBeenCalledWith(["repo-auth"], undefined);

    unmount();

    await act(async () => {
      await i18n.changeLanguage("en");
    });
    renderFailedTab(inventoryWith([tokenFailure]), { actionsDisabled: true });
    const enSettingsButton = screen.getByRole("button", {
      name: "Open GitHub Token Settings",
    });
    expect(enSettingsButton).toBeDisabled();
  });
});
