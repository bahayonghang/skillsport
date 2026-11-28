import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";

import {
  SETTINGS_PAGES,
  getSettingsPagePath,
  type SettingsPageId,
} from "@/components/settings/settingsPages";
import { cn } from "@/lib/utils";

interface SettingsSideNavProps {
  activePageId: SettingsPageId;
}

// Settings horizontal top navigation placed inside the non-scrolling Settings
// header block directly beneath PageHeader (L2 `glass-panel rounded-card`).
// Items share the main sidebar's activation language (DESIGN.md
// nav-item-active): mint tint + 1px mint stroke + mint text,
// `aria-current="page"`, no fill / glow / edge bar.
export function SettingsSideNav({ activePageId }: SettingsSideNavProps) {
  const { t } = useTranslation();
  const navigate = useNavigate();

  return (
    <nav aria-label={t("settings.pages.navAriaLabel")} className="min-w-0">
      <div className="glass-panel scrollbar-subtle flex w-fit max-w-full items-center gap-1.5 overflow-x-auto rounded-card p-1.5">
        {SETTINGS_PAGES.map((page) => {
          const active = page.id === activePageId;
          const Icon = page.icon;

          return (
            <button
              key={page.id}
              type="button"
              aria-current={active ? "page" : undefined}
              data-settings-page-nav={page.id}
              onClick={() => navigate(getSettingsPagePath(page.id))}
              className={cn(
                "focus-ring group flex h-10 min-h-[40px] shrink-0 items-center gap-2 rounded-pill border px-3.5 text-left text-sm transition-[transform,background-color,color,border-color] duration-150 active:translate-y-px motion-reduce:transition-none motion-reduce:active:translate-y-0",
                active
                  ? "tint-primary border-primary-stroke font-semibold text-primary-text"
                  : "border-transparent text-muted-foreground hover:bg-accent hover:text-foreground",
              )}
            >
              <Icon className="size-4 shrink-0" aria-hidden="true" />
              <span className="whitespace-nowrap">{t(page.titleKey)}</span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
