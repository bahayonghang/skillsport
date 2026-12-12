# Portable library bundles

Use **Central Skills** to export a `.skillport` bundle. It includes skill files, tags, tag groups, saved views and source registries. The bundle transfers your library and excludes your profile settings, installations, projects and credentials managed by `SecretStore`. The older JSON state format is unsupported.

**Before sharing**, check the included files for secrets such as tokens or API keys. Export copies skill files unchanged. Keep the bundle private until you have checked them.

## Import

1. Choose the intended target and open the bundle in Central.
2. Review the preview. Identical content is skipped. Confirm any replacements after reviewing conflicts. Replaced skills have backups.
3. Apply and check the result. If a refresh fails, reload to check what was written before retrying.

See [Central Skills](../guide/central-skills.md).
