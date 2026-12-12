# Settings

Use the left rail to select a category. Search by a label in either language or a setting key to jump to a row.

| Category | Controls |
| --- | --- |
| Appearance | Language, theme, material and fonts |
| Connections | SSH and WSL targets |
| Platforms | Supported agents and custom platforms |
| Integrations | GitHub and AI configuration |
| Skill sources | Source registries |
| About | Version and update checks |

## Behaviour rules

- **Local-first** — preferences stay local. Credentials are protected separately by `SecretStore`.
- **Saving** — appearance changes apply immediately. Follow the save and validation controls on connection and integration forms.
- **No hidden migrations**: switching the active SSH target swaps the cache file rather than mutating the previous one.
- **Hidden paths**: secrets (GitHub PAT, AI keys, SSH passwords) appear masked after first save and can be cleared but not re-displayed in plain text.

## Recommended order for a fresh install

1. Add a **GitHub PAT** if you plan to use Marketplace or GitHub Import.
2. Configure an **AI** provider only if you want to generate explanations.
3. Add local project directories in **Projects**.
4. Optionally hide platforms you never use under **Platform Visibility**.
5. Add **Remote Targets** if you manage SSH-accessible machines.

You can revisit any of these any time. None of them is required for the basic Central → Platform install workflow.

## Where to go next

- Theme and language: [i18n and Themes](./i18n-and-themes).
- Resolve platform issues you might hit: [Troubleshooting](./troubleshooting).

---

Last reviewed: 2026-05-04
