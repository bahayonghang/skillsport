use std::ffi::OsString;
use std::path::{Path, PathBuf};

mod app_data;
mod skills_cli;
pub use app_data::AppDataDirOverrideError;
pub use skills_cli::{
    skills_cli_local_home, skills_cli_remove_recovery_dir,
    skills_cli_remove_recovery_dir_for_target,
    skills_cli_remove_recovery_dir_for_target_from_app_data,
    skills_cli_remove_recovery_dir_from_app_data, skills_cli_update_recovery_dir,
    skills_cli_update_recovery_dir_from_app_data, SKILLS_CLI_DIR_NAME,
    SKILLS_CLI_REMOVE_RECOVERY_DIR_NAME, SKILLS_CLI_UPDATE_RECOVERY_DIR_NAME,
};

pub const APP_DATA_DIR_NAME: &str = ".skillsmanage";
pub const RULES_APP_DIR_NAME: &str = ".skillport";
pub const RULES_DIR_NAME: &str = "rules";

pub fn rules_dir_from_home(home: &Path) -> PathBuf {
    home.join(RULES_APP_DIR_NAME).join(RULES_DIR_NAME)
}

pub fn rule_tool_dir_from_home(home: &Path, omp: bool) -> PathBuf {
    if omp {
        home.join(".omp").join("agent").join(RULES_DIR_NAME)
    } else {
        home.join(".claude").join(RULES_DIR_NAME)
    }
}

pub fn rule_tool_uses_default_root_with<F>(omp: bool, mut get_var: F) -> bool
where
    F: FnMut(&str) -> Option<OsString>,
{
    let vars: &[&str] = if omp {
        &[
            "PI_CODING_AGENT_DIR",
            "PI_CONFIG_DIR",
            "OMP_PROFILE",
            "PI_PROFILE",
        ]
    } else {
        &["CLAUDE_CONFIG_DIR"]
    };
    vars.iter()
        .all(|key| non_empty_os_env(get_var(key)).is_none())
}
pub const CENTRAL_SKILLS_REL_FROM_HOME: &str = ".skillsmanage/skills";
pub const REMOTE_REPOS_REL_FROM_HOME: &str = ".skillsmanage/repos";
pub const TARGETS_CACHE_DIR_NAME: &str = "targets";
pub const UNIVERSAL_AGENTS_DIR_NAME: &str = ".agents";
pub const UNIVERSAL_SKILLS_REL: &str = ".agents/skills";
const APP_DATABASE_FILE_NAME: &str = "db.sqlite";

static APP_DATA_DIR: app_data::AppDataDirSlot = app_data::AppDataDirSlot::new();

/*
 * ========================================================================
 * 步骤1：解析用户家目录
 * ========================================================================
 * 目标：
 * 1) 统一后端家目录解析规则
 * 2) 在 Windows 下优先兼容 USERPROFILE 与 HOMEDRIVE/HOMEPATH，
 *    非 Windows 平台保持 HOME 优先
 */
pub fn resolve_home_dir() -> PathBuf {
    resolve_home_dir_from_env_vars(
        std::env::var_os("HOME"),
        std::env::var_os("USERPROFILE"),
        std::env::var_os("HOMEDRIVE"),
        std::env::var_os("HOMEPATH"),
    )
}

fn resolve_home_dir_from_env_vars(
    home: Option<OsString>,
    userprofile: Option<OsString>,
    homedrive: Option<OsString>,
    homepath: Option<OsString>,
) -> PathBuf {
    #[cfg(windows)]
    {
        // 1.1 Windows 优先使用 USERPROFILE
        if let Some(user_profile) = non_empty_os_env(userprofile) {
            return PathBuf::from(user_profile);
        }

        // 1.2 再回退到 HOMEDRIVE + HOMEPATH
        if let (Some(home_drive), Some(home_path)) =
            (non_empty_os_env(homedrive), non_empty_os_env(homepath))
        {
            return PathBuf::from(format!(
                "{}{}",
                home_drive.to_string_lossy(),
                home_path.to_string_lossy()
            ));
        }

        // 1.3 Windows 兼容 Git Bash / MSYS HOME，但只作为最后的 shell fallback
        if let Some(home) = non_empty_os_env(home) {
            return PathBuf::from(home);
        }

        // 1.4 全部缺失时保底回退到当前平台临时目录
        std::env::temp_dir()
    }

    #[cfg(not(windows))]
    {
        // 1.1 非 Windows 平台优先使用 HOME
        if let Some(home) = non_empty_os_env(home) {
            return PathBuf::from(home);
        }

        // 1.2 兼容 USERPROFILE / HOMEDRIVE+HOMEPATH 的跨平台测试夹具
        if let Some(user_profile) = non_empty_os_env(userprofile) {
            return PathBuf::from(user_profile);
        }

        if let (Some(home_drive), Some(home_path)) =
            (non_empty_os_env(homedrive), non_empty_os_env(homepath))
        {
            return PathBuf::from(format!(
                "{}{}",
                home_drive.to_string_lossy(),
                home_path.to_string_lossy()
            ));
        }

        // 1.3 全部缺失时保底回退到当前平台临时目录
        std::env::temp_dir()
    }
}

pub fn resolve_home_dir_with<F>(mut get_var: F) -> PathBuf
where
    F: FnMut(&str) -> Option<String>,
{
    resolve_home_dir_from_env_vars(
        get_var("HOME").map(OsString::from),
        get_var("USERPROFILE").map(OsString::from),
        get_var("HOMEDRIVE").map(OsString::from),
        get_var("HOMEPATH").map(OsString::from),
    )
}

/*
 * ========================================================================
 * 步骤2：构造技能存储目录
 * ========================================================================
 * 目标：
 * 1) 将 SkillPort 私有中央仓库隔离到 `~/.skillsmanage/skills`
 * 2) 保留 `~/.agents/skills` 作为 Universal Agents 安装目标
 */
pub fn central_skills_dir() -> PathBuf {
    // Keep Central store writes next to the selected app data DB. On Windows
    // this preserves an existing Git Bash HOME-backed DB/store until the user
    // explicitly moves it through Central store location preview/apply.
    app_data_dir().join("skills")
}

pub fn central_skills_dir_from_home(home_dir: &Path) -> PathBuf {
    // 2.1 在家目录下拼出 SkillPort 私有中央技能目录
    home_dir.join(".skillsmanage").join("skills")
}

/// 只排除操作生成的同级目录，不能按点号或前缀隐藏用户技能。
/// 重扫会清理缺席的技能记录；此判断不授予删除或恢复目录的权限。
pub(crate) fn is_skill_operation_dir(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some((id, token)) = [
        ".skillport-update-staging-",
        ".skillport-update-backup-",
        ".skillport-delete-backup-",
    ]
    .into_iter()
    .find_map(|prefix| name.strip_prefix(prefix))
    .and_then(|suffix| suffix.rsplit_once('-')) else {
        return false;
    };
    id.len() == 36
        && uuid::Uuid::try_parse(id).is_ok()
        && token.len() == 16
        && token.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn universal_skills_dir() -> PathBuf {
    universal_skills_dir_from_home(&resolve_home_dir())
}

pub fn universal_skills_dir_from_home(home_dir: &Path) -> PathBuf {
    // 2.2 在家目录下拼出 Universal Agents 技能目录
    home_dir.join(".agents").join("skills")
}

#[derive(Debug, Clone, Copy)]
pub struct PlatformPathSpec<'a> {
    pub agent_id: &'a str,
    pub global_skills_dir: &'a str,
    pub project_skills_dir: Option<&'a str>,
}

/// A platform path lookup referenced an agent id with no registered
/// [`PlatformPathSpec`]. Display text preserves the historical string-error
/// wording verbatim.
#[derive(Debug, thiserror::Error)]
#[error("Agent '{0}' not found")]
pub struct AgentPathSpecNotFound(pub String);

pub fn platform_global_skills_dir(
    agent_id: &str,
    specs: &[PlatformPathSpec<'_>],
) -> Result<PathBuf, AgentPathSpecNotFound> {
    let spec = find_platform_path_spec(agent_id, specs)?;
    Ok(expand_home_path(spec.global_skills_dir))
}

pub fn platform_project_skills_dir(
    agent_id: &str,
    specs: &[PlatformPathSpec<'_>],
) -> Result<Option<PathBuf>, AgentPathSpecNotFound> {
    let spec = find_platform_path_spec(agent_id, specs)?;
    Ok(spec
        .project_skills_dir
        .and_then(non_empty_str)
        .map(|path| PathBuf::from(path.replace('\\', "/"))))
}

pub fn platform_global_skills_dir_for_remote(
    agent_id: &str,
    specs: &[PlatformPathSpec<'_>],
    remote_home: &str,
) -> Result<String, AgentPathSpecNotFound> {
    let spec = find_platform_path_spec(agent_id, specs)?;
    Ok(expand_remote_home_path(spec.global_skills_dir, remote_home))
}

pub fn platform_project_skills_dir_for_remote(
    agent_id: &str,
    specs: &[PlatformPathSpec<'_>],
    remote_home: &str,
) -> Result<Option<String>, AgentPathSpecNotFound> {
    let spec = find_platform_path_spec(agent_id, specs)?;
    Ok(spec
        .project_skills_dir
        .and_then(non_empty_str)
        .map(|path| expand_remote_home_path(path, remote_home).replace('\\', "/")))
}

fn find_platform_path_spec<'a>(
    agent_id: &str,
    specs: &'a [PlatformPathSpec<'a>],
) -> Result<&'a PlatformPathSpec<'a>, AgentPathSpecNotFound> {
    specs
        .iter()
        .find(|spec| spec.agent_id == agent_id)
        .ok_or_else(|| AgentPathSpecNotFound(agent_id.to_string()))
}

fn non_empty_str(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/*
 * ========================================================================
 * 步骤3：补充应用数据与展示路径工具
 * ========================================================================
 * 目标：
 * 1) 统一 `.skillsmanage` 数据目录解析
 * 2) 统一 `~` 展开与 Path -> String 转换
 */
/// The app data directory every path below it derives from: the override when
/// a shell installed one, otherwise [`default_app_data_dir`].
pub fn app_data_dir() -> PathBuf {
    APP_DATA_DIR.resolve(default_app_data_dir)
}

/// Point the whole app data directory (database, logs, locks, protected
/// secrets, recovery and cache dirs) at `dir` for the rest of the process.
/// Only the 2.0 desktop binary calls this, from `main` before anything
/// resolves a path; it is refused once set or after the first resolution.
pub fn set_app_data_dir_override(dir: impl Into<PathBuf>) -> Result<(), AppDataDirOverrideError> {
    APP_DATA_DIR.set(dir.into())
}

/// The installed override, if any.
pub fn app_data_dir_override() -> Option<&'static Path> {
    APP_DATA_DIR.overridden()
}

/// The SQLite database of the app data directory.
pub fn app_database_path() -> PathBuf {
    app_data_dir().join(APP_DATABASE_FILE_NAME)
}

/// The 1.x policy, ignoring any override.
pub fn default_app_data_dir() -> PathBuf {
    // 3.1 复用家目录规则构造应用数据目录；Windows 兼容旧 Git Bash HOME 数据目录
    app_data_dir_from_env_vars(
        std::env::var_os("HOME"),
        std::env::var_os("USERPROFILE"),
        std::env::var_os("HOMEDRIVE"),
        std::env::var_os("HOMEPATH"),
    )
}
pub fn central_mutation_lock_path() -> PathBuf {
    app_data_dir().join("locks").join("central-mutation.lock")
}

pub fn expand_home_path(path: &str) -> PathBuf {
    expand_home_path_with_home(path, &resolve_home_dir())
}

pub fn expand_remote_home_path(path: &str, remote_home: &str) -> String {
    let trimmed = path.trim();
    if trimmed == "~" {
        let home = remote_home.trim_end_matches('/');
        if home.is_empty() && remote_home.starts_with('/') {
            return "/".to_string();
        }
        return home.to_string();
    }

    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        return remote_join_home(remote_home, rest);
    }

    trimmed.to_string()
}

pub fn path_to_string(path: &Path) -> String {
    // 3.2 用 lossy 规则统一路径序列化
    path.to_string_lossy().into_owned()
}

pub fn strip_windows_extended_path_prefix(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    if normalized
        .get(.."//?/UNC/".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("//?/UNC/"))
    {
        return format!("//{}", &normalized["//?/UNC/".len()..]);
    }

    if let Some(path) = normalized.strip_prefix("//?/") {
        return path.to_owned();
    }

    normalized
}

pub fn normalize_stored_path(path: &str) -> String {
    let mut value = strip_windows_extended_path_prefix(path.trim());
    #[cfg(target_os = "macos")]
    {
        value = strip_macos_private_aliases(&value);
    }
    while value.len() > 1 && value.ends_with('/') {
        value.pop();
    }
    value
}

#[cfg(target_os = "macos")]
fn strip_macos_private_aliases(path: &str) -> String {
    const ALIASES: [(&str, &str); 3] = [
        ("/private/var", "/var"),
        ("/private/tmp", "/tmp"),
        ("/private/etc", "/etc"),
    ];

    for (private_root, public_root) in ALIASES {
        if let Some(rest) = path.strip_prefix(private_root) {
            if rest.is_empty() {
                return public_root.to_string();
            }
            if rest.starts_with('/') {
                return format!("{public_root}{rest}");
            }
        }
    }

    path.to_string()
}

pub fn paths_equivalent(left: &Path, right: &Path) -> bool {
    resolved_path_key(left) == resolved_path_key(right)
}

/// Like [`paths_equivalent`], but never follows the final component: a
/// symlink/junction slot and the directory it points to are different
/// physical paths. Ancestors are still canonicalized (8.3 names, extended prefix).
pub fn slot_paths_equivalent(left: &Path, right: &Path) -> bool {
    normalize_slot_path(left) == normalize_slot_path(right)
}

fn normalize_slot_path(path: &Path) -> String {
    let resolved = match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
            canonicalize_path_with_missing(parent).join(name)
        }
        _ => canonicalize_path_with_missing(path),
    };
    let value = normalize_stored_path(&resolved.to_string_lossy());

    #[cfg(windows)]
    let value = value.to_ascii_lowercase();

    value
}

pub fn canonicalize_path_with_missing(path: &Path) -> PathBuf {
    if let Ok(resolved) = path.canonicalize() {
        return resolved;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(file_name)) => canonicalize_path_with_missing(parent).join(file_name),
        _ => path.to_path_buf(),
    }
}

/// Lexical comparison key for prefix/containment checks that must not touch
/// the filesystem (dangling links, bulk sweeps). Strips the Windows `\\?\`
/// prefix, uses `/` separators, resolves `.` / `..` lexically, trims trailing
/// separators, and lowercases on Windows. It does not canonicalize; callers
/// that need 8.3/symlink equivalence add canonical root variants themselves
/// (see [`attributable_central_roots_with`]).
pub fn path_comparison_key(path: &Path) -> String {
    let value = lexical_normalize_slash_path(&normalize_stored_path(&path.to_string_lossy()));

    #[cfg(windows)]
    let value = value.to_ascii_lowercase();

    value
}

/// True when `child` equals `root` or lies below it, by lexical comparison
/// key (component-aware: `/a/skills` does not contain `/a/skills-old`).
pub fn path_is_within(root: &Path, child: &Path) -> bool {
    key_is_within(&path_comparison_key(root), &path_comparison_key(child))
}

/// Component-aware containment over two keys produced by
/// [`path_comparison_key`] or [`remote_path_comparison_key`].
pub fn key_is_within(root_key: &str, child_key: &str) -> bool {
    if root_key.is_empty() {
        return false;
    }
    if child_key == root_key {
        return true;
    }
    let prefix = if root_key.ends_with('/') {
        root_key.to_string()
    } else {
        format!("{root_key}/")
    };
    child_key.starts_with(&prefix)
}

/// POSIX lexical comparison key for remote paths (case-sensitive).
pub fn remote_path_comparison_key(path: &str) -> String {
    let mut value = path.trim().to_string();
    while value.len() > 1 && value.ends_with('/') {
        value.pop();
    }
    lexical_normalize_slash_path(&value)
}

/// Central roots whose links SkillPort may treat as its own: the configured
/// root plus the default app-data and home-derived roots (a previous
/// location). Each root is returned raw and canonicalized, deduplicated by
/// comparison key.
pub fn attributable_central_roots(current: &Path) -> Vec<PathBuf> {
    attributable_central_roots_with(
        current,
        &[
            central_skills_dir(),
            central_skills_dir_from_home(&resolve_home_dir()),
        ],
    )
}

pub fn attributable_central_roots_with(current: &Path, defaults: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for candidate in std::iter::once(current.to_path_buf()).chain(defaults.iter().cloned()) {
        if candidate.as_os_str().is_empty() {
            continue;
        }
        let canonical = canonicalize_path_with_missing(&candidate);
        for path in [candidate, canonical] {
            if seen.insert(path_comparison_key(&path)) {
                roots.push(path);
            }
        }
    }
    roots
}

/// Remote counterpart of [`attributable_central_roots`]: the configured
/// Central root and `<remote_home>/.skillsmanage/skills`, as comparison keys.
pub fn remote_attributable_central_roots(current: &str, remote_home: &str) -> Vec<String> {
    let mut roots = Vec::new();
    for candidate in [current.to_string(), remote_central_skills_root(remote_home)] {
        let key = remote_path_comparison_key(&candidate);
        if key.starts_with('/') && key != "/" && !roots.contains(&key) {
            roots.push(key);
        }
    }
    roots
}

fn lexical_normalize_slash_path(value: &str) -> String {
    let (prefix, rest) = if let Some(rest) = value.strip_prefix("//") {
        ("//", rest)
    } else if let Some(rest) = value.strip_prefix('/') {
        ("/", rest)
    } else {
        ("", value)
    };
    let mut parts: Vec<&str> = Vec::new();
    for segment in rest.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                let can_pop = parts
                    .last()
                    .is_some_and(|last| *last != ".." && !last.ends_with(':'));
                if can_pop {
                    parts.pop();
                } else if prefix.is_empty() && parts.last().is_none_or(|last| *last == "..") {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    format!("{prefix}{}", parts.join("/"))
}

/// Comparison key behind [`paths_equivalent`]: every link is resolved, and a
/// missing tail is kept. Reads the filesystem.
pub(crate) fn resolved_path_key(path: &Path) -> String {
    let resolved = canonicalize_path_with_missing(path);
    let value = normalize_stored_path(&resolved.to_string_lossy());

    #[cfg(windows)]
    let value = value.to_ascii_lowercase();

    value
}

fn expand_home_path_with_home(path: &str, home_dir: &Path) -> PathBuf {
    let trimmed = path.trim();
    if trimmed == "~" {
        return home_dir.to_path_buf();
    }

    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        return home_dir.join(rest);
    }

    PathBuf::from(trimmed)
}

fn app_data_dir_from_env_vars(
    home: Option<OsString>,
    userprofile: Option<OsString>,
    homedrive: Option<OsString>,
    homepath: Option<OsString>,
) -> PathBuf {
    let preferred_home = resolve_home_dir_from_env_vars(
        home.clone(),
        userprofile.clone(),
        homedrive.clone(),
        homepath.clone(),
    );
    let preferred_app_dir = app_data_dir_from_home(&preferred_home);

    #[cfg(windows)]
    {
        if preferred_app_dir.join(APP_DATABASE_FILE_NAME).exists() {
            return preferred_app_dir;
        }

        let legacy_home =
            resolve_windows_legacy_home_dir_from_env_vars(home, userprofile, homedrive, homepath);
        if !paths_equivalent(&preferred_home, &legacy_home) {
            let legacy_app_dir = app_data_dir_from_home(&legacy_home);
            if legacy_app_dir.join(APP_DATABASE_FILE_NAME).exists() {
                return legacy_app_dir;
            }
        }
    }

    preferred_app_dir
}

fn app_data_dir_from_home(home_dir: &Path) -> PathBuf {
    home_dir.join(APP_DATA_DIR_NAME)
}

#[cfg(windows)]
fn resolve_windows_legacy_home_dir_from_env_vars(
    home: Option<OsString>,
    userprofile: Option<OsString>,
    homedrive: Option<OsString>,
    homepath: Option<OsString>,
) -> PathBuf {
    if let Some(home) = non_empty_os_env(home) {
        return PathBuf::from(home);
    }

    if let Some(user_profile) = non_empty_os_env(userprofile) {
        return PathBuf::from(user_profile);
    }

    if let (Some(home_drive), Some(home_path)) =
        (non_empty_os_env(homedrive), non_empty_os_env(homepath))
    {
        return PathBuf::from(format!(
            "{}{}",
            home_drive.to_string_lossy(),
            home_path.to_string_lossy()
        ));
    }

    std::env::temp_dir()
}

fn non_empty_os_env(value: Option<OsString>) -> Option<OsString> {
    value.filter(|value| !value.to_string_lossy().trim().is_empty())
}

fn remote_join_home(remote_home: &str, child: &str) -> String {
    let home = remote_home.trim_end_matches('/');
    let child = child.trim_start_matches(['/', '\\']).replace('\\', "/");

    if child.is_empty() {
        return home.to_string();
    }

    if home.is_empty() || home == "/" {
        format!("/{}", child)
    } else {
        format!("{}/{}", home, child)
    }
}

pub fn remote_join(parent: &str, child: &str) -> String {
    let parent = parent.trim_end_matches('/');
    let child = child.trim_start_matches('/');
    if parent.is_empty() || parent == "/" {
        format!("/{}", child)
    } else if child.is_empty() {
        parent.to_string()
    } else {
        format!("{}/{}", parent, child)
    }
}

pub fn remote_central_skills_root(remote_home: &str) -> String {
    remote_join(remote_home, CENTRAL_SKILLS_REL_FROM_HOME)
}

pub fn remote_repos_root(remote_home: &str) -> String {
    remote_join(remote_home, REMOTE_REPOS_REL_FROM_HOME)
}

#[cfg(test)]
mod tests;
