import type { ComponentProps } from "react";
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";

import {
  RemoteTargetsSettingsSection,
  type SshTargetFormState,
  type WslTargetFormState,
} from "@/components/settings/RemoteTargetsSettingsSection";
import type { TargetConfigQuarantineStatus, TargetSummary } from "@/types";

const LOCAL_TARGET: TargetSummary = {
  id: "local",
  kind: "local",
  label: "Local",
  isActive: true,
};

const SSH_TARGET: TargetSummary = {
  id: "ssh-1",
  kind: "ssh",
  label: "Prod Box",
  host: "10.0.0.12",
  port: 22,
  username: "deploy",
  authMethod: "key",
  keyPath: "~/.ssh/id_ed25519",
  remoteOs: "linux",
  remoteHome: "/home/deploy",
  cacheDbPath: "~/.skillsmanage/targets/ssh-1.db",
  isActive: false,
};

const WSL_TARGET: TargetSummary = {
  id: "wsl-1",
  kind: "wsl",
  label: "Ubuntu Work",
  distribution: "Ubuntu-24.04",
  remoteOs: "linux",
  remoteHome: "/home/dev",
  isActive: false,
};

const DEFAULT_SSH_FORM: SshTargetFormState = {
  label: "Staging",
  host: "10.0.0.20",
  username: "ubuntu",
  port: "22",
  authMethod: "key",
  keyPath: "~/.ssh/id_ed25519",
  password: "",
};

const DEFAULT_WSL_FORM: WslTargetFormState = {
  label: "Debian",
  distribution: "Debian",
};

type Props = ComponentProps<typeof RemoteTargetsSettingsSection>;

function createProps(overrides: Partial<Props> = {}): Props {
  return {
    activeTarget: LOCAL_TARGET,
    deletingTargetId: null,
    editingTargetId: null,
    isCreatingTarget: false,
    isLoadingTargets: false,
    isLoadingWslDistributions: false,
    switchingTargetId: null,
    sshTargetEditForm: DEFAULT_SSH_FORM,
    sshTargetForm: DEFAULT_SSH_FORM,
    sshTargetPasswordUpdates: {},
    targetMessage: null,
    quarantineStatus: null,
    quarantineStatusError: null,
    targets: [LOCAL_TARGET, SSH_TARGET, WSL_TARGET],
    testingTargetId: null,
    updatingPasswordTargetId: null,
    updatingTargetId: null,
    wslDistributionError: null,
    wslDistributions: [
      {
        name: "Ubuntu-24.04",
        isDefault: true,
        state: "Running",
        version: "2",
      },
      {
        name: "Debian",
        isDefault: false,
        state: "Stopped",
        version: "2",
      },
    ],
    wslTargetEditForm: DEFAULT_WSL_FORM,
    wslTargetForm: DEFAULT_WSL_FORM,
    onCancelEditTarget: vi.fn(),
    onCreateSshTarget: vi.fn(),
    onCreateWslTarget: vi.fn(),
    onDeleteTarget: vi.fn(),
    onOpenLocalRemoteSync: vi.fn(),
    onRefreshWslDistributions: vi.fn(),
    onStartEditTarget: vi.fn(),
    onSwitchTarget: vi.fn(),
    onTestExistingTarget: vi.fn(),
    onTestNewSshTarget: vi.fn(),
    onTestNewWslTarget: vi.fn(),
    onUpdateExistingTargetPassword: vi.fn(),
    onUpdateSshTarget: vi.fn(),
    onUpdateSshTargetEditForm: vi.fn(),
    onUpdateSshTargetForm: vi.fn(),
    onUpdateTargetPassword: vi.fn(),
    onUpdateWslTarget: vi.fn(),
    onUpdateWslTargetEditForm: vi.fn(),
    onUpdateWslTargetForm: vi.fn(),
    ...overrides,
  };
}

describe("RemoteTargetsSettingsSection", () => {
  it("arranges Add SSH and Add WSL creation cards side-by-side at >= xl with consecutive h2 -> h3 headings and linked forms", () => {
    const props = createProps();
    const { container } = render(<RemoteTargetsSettingsSection {...props} />);

    const section = container.querySelector('[data-settings-section="remote-targets"]');
    expect(section).not.toBeNull();
    expect(section!.querySelectorAll(".glass-panel")).toHaveLength(0);

    expect(
      screen.getByRole("heading", { level: 2, name: "目标管理" }),
    ).toBeInTheDocument();

    const sshHeading = screen.getByRole("heading", {
      level: 3,
      name: "新增 SSH 目标",
    });
    const wslHeading = screen.getByRole("heading", {
      level: 3,
      name: "新增 WSL 发行版",
    });

    const sshCard = sshHeading.closest(".rounded-inner");
    const wslCard = wslHeading.closest(".rounded-inner");
    expect(sshCard).not.toBeNull();
    expect(wslCard).not.toBeNull();
    expect(sshCard!.parentElement).toBe(wslCard!.parentElement);
    expect(sshCard!.parentElement).toHaveClass(
      "grid",
      "grid-cols-1",
      "gap-4",
      "xl:grid-cols-2",
    );

    // Creation forms inside half-width xl cards use 2-column grids rather than 6/4-col tracks
    const sshLabelField = within(sshCard as HTMLElement).getByLabelText("别名");
    const sshGrid = sshLabelField.parentElement?.parentElement;
    expect(sshGrid).toHaveClass("grid", "grid-cols-1", "sm:grid-cols-2");
    expect(sshGrid).not.toHaveClass("xl:grid-cols-6");

    const wslLabelField = within(wslCard as HTMLElement).getByLabelText("WSL 别名");
    const wslGrid = wslLabelField.parentElement?.parentElement;
    expect(wslGrid).toHaveClass("grid", "grid-cols-1", "sm:grid-cols-2");
    expect(wslGrid).not.toHaveClass("xl:grid-cols-4");

    // Both forms stay simultaneously visible with linked labels, actions, and helper hints
    expect(within(sshCard as HTMLElement).getByLabelText("主机")).toBeInTheDocument();
    expect(within(sshCard as HTMLElement).getByLabelText("用户")).toBeInTheDocument();
    expect(within(sshCard as HTMLElement).getByLabelText("端口")).toBeInTheDocument();
    expect(within(sshCard as HTMLElement).getByLabelText("SSH 密钥路径")).toBeInTheDocument();
    expect(within(wslCard as HTMLElement).getByLabelText("WSL 发行版")).toBeInTheDocument();

    expect(screen.getByText(/SkillPort 支持 SSH key 和账号密码两种登录/)).toBeInTheDocument();
    expect(screen.getByText(/密码登录目标如果重装系统凭据/)).toBeInTheDocument();
    expect(screen.getByText(/SSH key path 在 Windows 上通常是/)).toBeInTheDocument();
    expect(screen.getByText(/WSL 目标通过 wsl.exe 执行/)).toBeInTheDocument();

    fireEvent.click(within(sshCard as HTMLElement).getByRole("button", { name: "测试" }));
    fireEvent.click(within(sshCard as HTMLElement).getByRole("button", { name: "新增 SSH" }));
    fireEvent.click(within(wslCard as HTMLElement).getByRole("button", { name: "刷新 WSL 列表" }));
    fireEvent.click(within(wslCard as HTMLElement).getByRole("button", { name: "测试" }));
    fireEvent.click(within(wslCard as HTMLElement).getByRole("button", { name: "新增 WSL" }));

    expect(props.onTestNewSshTarget).toHaveBeenCalledTimes(1);
    expect(props.onCreateSshTarget).toHaveBeenCalledTimes(1);
    expect(props.onRefreshWslDistributions).toHaveBeenCalledTimes(1);
    expect(props.onTestNewWslTarget).toHaveBeenCalledTimes(1);
    expect(props.onCreateWslTarget).toHaveBeenCalledTimes(1);
  });

  it("keeps the full-width target list, quarantine evidence, inline actions, and inline edit form intact", () => {
    const quarantineStatus: TargetConfigQuarantineStatus = {
      version: 1,
      activeTargetReset: true,
      incidents: [
        {
          domain: "ssh",
          detectedAt: "2026-11-28T09:00:00Z",
          reasonCode: "invalid_schema",
          sourceBytes: 512,
          sourceSha256: "abcdef1234567890",
        },
      ],
    };
    const props = createProps({
      quarantineStatus,
      editingTargetId: "ssh-1",
    });

    render(<RemoteTargetsSettingsSection {...props} />);

    const quarantineBanner = screen
      .getByText("已隔离无效的目标配置")
      .closest('[role="status"]');
    expect(quarantineBanner).not.toBeNull();
    expect(quarantineBanner).toHaveTextContent("abcdef123456");
    expect(quarantineBanner).toHaveTextContent("原当前目标已失效，应用已回退到本机。");

    expect(screen.getByText("管理当前电脑上的 skills。")).toBeInTheDocument();
    expect(screen.getByText("Prod Box")).toBeInTheDocument();
    expect(screen.getByText("Ubuntu Work")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "编辑目标 Ubuntu Work" }));
    expect(props.onStartEditTarget).toHaveBeenCalledWith(WSL_TARGET);

    fireEvent.click(screen.getByRole("button", { name: "保存修改" }));
    expect(props.onUpdateSshTarget).toHaveBeenCalledWith(SSH_TARGET);

    fireEvent.click(screen.getByRole("button", { name: "编辑目标 Prod Box" }));
    expect(props.onCancelEditTarget).toHaveBeenCalledTimes(1);
  });
});
