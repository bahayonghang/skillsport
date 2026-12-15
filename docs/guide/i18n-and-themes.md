# Language and appearance

Open **Settings → Appearance**. Choose English or Simplified Chinese. If no language preference exists, SkillPort follows the system language and uses English when Chinese is not selected.

## Theme and window material

- Follow the system theme or select light or dark. You can also switch from the title bar.
- On Windows 11 build 22621 or newer choose Mica, Mica Alt or solid. High contrast, unavailable transparency, earlier Windows builds, macOS and Linux use opaque backgrounds.
- Choose a system or custom font, an optional fallback for missing glyphs and a scale from 80% to 150%. A fallback does not replace glyphs the main font already provides.

## Translation files

The GPUI build reads `crates/skillport-desktop/assets/locales/en.json` and `crates/skillport-desktop/assets/locales/zh.json` and generates typed keys. Keep keys, interpolation variables and plurals consistent. See [GPUI desktop](../architecture/frontend.md).
