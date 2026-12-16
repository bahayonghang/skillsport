# 语言与外观

打开「设置 → 外观」，选择英文或简体中文。未指定语言时跟随系统语言，非中文系统默认使用英文。

## 主题与窗口材质

- 跟随系统主题或指定浅色、深色。标题栏也可以切换明暗。
- Windows 11 build 22621 及以上可选 Mica、Mica Alt 或不透明。高对比度、无法开启透明、较早版本 Windows、macOS 和 Linux 使用不透明背景。
- 可选系统字体或自定义字体、补缺字的回退字体，以及 80% 到 150% 的缩放比例。回退字体不会覆盖主字体已有的字形。

## 翻译文件

GPUI 构建时读取 `crates/skillport-desktop/assets/locales/en.json` 和 `crates/skillport-desktop/assets/locales/zh.json` 并生成类型化键。键、插值变量和复数形式需保持一致。详见 [GPUI 桌面](../architecture/frontend.md)。
