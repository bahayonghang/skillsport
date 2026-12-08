import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import { Toaster } from "@/components/ui/toaster";
import App from "./App";
import { StartupGate } from "@/components/startup/StartupGate";
import "./index.css";
// Initialize i18n before rendering the app
import "./i18n";
// Initialize the glass theme before rendering so there is no flash
import {
  fontThemeModeForFlavor,
  useThemeStore,
} from "./stores/themeStore";
import { useWindowMaterialStore } from "./stores/windowMaterialStore";
import {
  DEFAULT_FONT_PREFERENCES,
  applyFontPreferences,
  loadFontPreferences,
} from "./lib/displayFont";
import {
  collectPreferenceBridgeValues,
  runPreferenceBridge,
} from "./lib/preferenceBridge";
import { installRuntimeLogger } from "./lib/runtimeLogger";
import { isTauriRuntime } from "@/lib/ipc";

// 浏览器演示态：先按命令名注册 IPC fixtures，再做任何会触发 invoke 的初始化。
// 动态 import 让 Tauri 生产入口不包含 fixtures；注册仍早于下面的 store init。
if (!isTauriRuntime()) {
  const { installBrowserIpcFixtures } = await import("./fixtures");
  installBrowserIpcFixtures();
}

// 1.1.4 preference bridge (spec §6.2): copy localStorage preferences into
// SQLite settings for 2.0. Read before themeStore.init(), which rewrites the
// theme key and removes the legacy Catppuccin keys; the write is best effort.
if (isTauriRuntime()) {
  void runPreferenceBridge(collectPreferenceBridgeValues());
}

// Apply theme synchronously before React renders to prevent flash of wrong theme
useThemeStore.getState().init();
// Window material starts opaque (data-window-material="none") and only turns
// translucent once Rust reports Mica; it then follows every theme commit.
void useWindowMaterialStore.getState().init();
const initialLegacyFontMode = fontThemeModeForFlavor(
  useThemeStore.getState().flavor,
);
// 字体偏好：先 apply 全局默认值（系统字体）避免 layout 跳动；IPC 完成后再覆盖
applyFontPreferences(DEFAULT_FONT_PREFERENCES);
void loadFontPreferences(initialLegacyFontMode).then((preferences) => {
  applyFontPreferences(preferences);
});
installRuntimeLogger();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <BrowserRouter>
      <StartupGate>
        <App />
      </StartupGate>
      <Toaster position="bottom-right" />
    </BrowserRouter>
  </React.StrictMode>,
);
