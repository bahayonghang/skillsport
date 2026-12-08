import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { AboutSettingsSection } from "@/components/settings/AboutSettingsSection";
import { useAppUpdateStore } from "@/stores/appUpdateStore";

const realCheckForUpdate = useAppUpdateStore.getState().checkForUpdate;
const realInstallUpdate = useAppUpdateStore.getState().installUpdate;

const DEFAULT_PROPS = {
  appVersion: "0.11.0",
  dbPathDisplay: "/Users/test/.skillsmanage/db.sqlite",
  repoUrl: "https://github.com/bahayonghang/skillsport",
};

describe("AboutSettingsSection", () => {
  beforeEach(() => {
    useAppUpdateStore.getState().reset();
  });

  afterEach(() => {
    cleanup();
    useAppUpdateStore.setState({
      checkForUpdate: realCheckForUpdate,
      installUpdate: realInstallUpdate,
    });
    useAppUpdateStore.getState().reset();
  });

  it("uses rounded-card on the outer L2 glass container with concentric inner cards", () => {
    render(<AboutSettingsSection {...DEFAULT_PROPS} />);

    const container = screen.getByTestId("about-cockpit");
    expect(container).toHaveClass("glass-panel");
    expect(container).toHaveClass("rounded-card");
    expect(container).not.toHaveClass("rounded-shell");

    const updateCard = screen.getByTestId("about-update-card");
    expect(updateCard).toHaveClass("rounded-inner");
    expect(updateCard).not.toHaveClass("glass-panel");
  });

  it("renders consecutive h2 summary and h3 sub-card headings without skipped levels", () => {
    render(<AboutSettingsSection {...DEFAULT_PROPS} />);

    expect(
      screen.getByRole("heading", { level: 2, name: "SkillPort" }),
    ).toBeInTheDocument();

    const subCardHeadings = screen.getAllByRole("heading", { level: 3 });
    expect(subCardHeadings.map((node) => node.textContent)).toEqual([
      "应用更新",
      "诊断信息",
      "技术栈",
      "帮助资源",
    ]);
    expect(screen.queryAllByRole("heading", { level: 4 })).toHaveLength(0);
  });

  it("leads with factual status and metadata instead of the Release Cockpit eyebrow badge", () => {
    render(<AboutSettingsSection {...DEFAULT_PROPS} />);

    expect(screen.queryByText(/Release Cockpit/i)).toBeNull();
    expect(screen.getAllByText("待检查").length).toBeGreaterThan(0);
    expect(screen.getByText("应用版本")).toBeInTheDocument();
    expect(screen.getAllByText("v0.11.0").length).toBeGreaterThan(0);
    expect(screen.getAllByText("更新通道").length).toBeGreaterThan(0);
    expect(screen.getByText("Stable")).toBeInTheDocument();
    expect(screen.getByText("平台")).toBeInTheDocument();
    expect(screen.getByText("Windows x64 NSIS")).toBeInTheDocument();
  });

  it("animates download progress with a clamped GPU scaleX transform and preserves ARIA semantics", () => {
    useAppUpdateStore.setState({
      status: "downloading",
      progress: { downloaded: 50, total: 100 },
    });

    render(<AboutSettingsSection {...DEFAULT_PROPS} />);

    const progressbar = screen.getByRole("progressbar", {
      name: "应用更新下载进度",
    });
    expect(progressbar).toHaveAttribute("aria-valuemin", "0");
    expect(progressbar).toHaveAttribute("aria-valuemax", "100");
    expect(progressbar).toHaveAttribute("aria-valuenow", "50");

    const indicator = progressbar.firstElementChild as HTMLElement | null;
    expect(indicator).not.toBeNull();
    expect(indicator).toHaveClass(
      "w-full",
      "origin-left",
      "transition-transform",
      "motion-reduce:transition-none",
    );
    expect(indicator).not.toHaveClass("transition-[width]");
    expect(indicator?.style.width).toBe("");
    expect(indicator?.style.transform).toBe("scaleX(0.5)");

    act(() => {
      useAppUpdateStore.setState({
        status: "downloading",
        progress: { downloaded: 0, total: null },
      });
    });
    expect(progressbar).toHaveAttribute("aria-valuenow", "0");
    expect(indicator?.style.transform).toBe("scaleX(0)");

    act(() => {
      useAppUpdateStore.setState({
        status: "downloading",
        progress: { downloaded: -20, total: 100 },
      });
    });
    expect(progressbar).toHaveAttribute("aria-valuenow", "0");
    expect(indicator?.style.transform).toBe("scaleX(0)");

    act(() => {
      useAppUpdateStore.setState({
        status: "downloading",
        progress: { downloaded: 250, total: 100 },
      });
    });
    expect(progressbar).toHaveAttribute("aria-valuenow", "100");
    expect(indicator?.style.transform).toBe("scaleX(1)");
  });

  it("wires check and install update actions and renders release notes", () => {
    const checkForUpdate = vi.fn().mockResolvedValue(undefined);
    const installUpdate = vi.fn().mockResolvedValue(undefined);
    useAppUpdateStore.setState({
      status: "available",
      latestVersion: "0.12.0",
      releaseNotes: "Improves Settings layout",
      checkForUpdate,
      installUpdate,
    });

    render(<AboutSettingsSection {...DEFAULT_PROPS} />);

    fireEvent.click(screen.getByRole("button", { name: /检查更新/ }));
    fireEvent.click(screen.getByRole("button", { name: /下载并安装/ }));

    expect(checkForUpdate).toHaveBeenCalledOnce();
    expect(installUpdate).toHaveBeenCalledOnce();
    expect(screen.getByText("v0.12.0 可用")).toBeInTheDocument();
    expect(screen.getByText("Improves Settings layout")).toBeInTheDocument();
  });
});
