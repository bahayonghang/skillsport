//! Platform rows. Source tabs limit the navigation counts, while origin and
//! free text narrow only the result list (1.x platformSkillViewModel).
use super::central::{natural, query::timestamp};
use crate::ui::skill_card::{platform_origin, InstallOrigin, LifetimeUsage, LinkType};
use skillport_core::db::{SkillForAgent, SkillRepository};
use skillport_core::services::usage::refresh_page::SkillUsageStat;
use std::cmp::Ordering;
use std::collections::HashMap;
mod batch;
pub use batch::{writable, Batch};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    #[default]
    All,
    User,
    Plugin,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Repository,
    Name,
    Installed,
    Updated,
    #[default]
    Calls,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Title {
    Label(String),
    Plugin,
    Local,
    Unknown,
}

#[derive(Clone)]
pub struct Group {
    pub key: String,
    pub title: Title,
    pub rows: Vec<usize>,
    order: u8,
    sort: String,
}

impl Group {
    fn for_skill(skill: &SkillForAgent, plugin: bool) -> Self {
        let (key, title, order) =
            if let Some(repo) = skill.repository.as_ref().filter(|r| !r.is_unknown) {
                (format!("repo:{}", repo.id), Title::Label(label(repo)), 1)
            } else if plugin {
                let root = skill.source_root.as_deref().unwrap_or_default();
                let parts: Vec<_> = root
                    .split(['\\', '/'])
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .collect();
                let slug = parts
                    .windows(4)
                    .find(|w| w[..2] == ["plugins", "cache"])
                    .map(|w| &w[2..])
                    .unwrap_or(&parts[parts.len().saturating_sub(2)..]);
                let title = if slug.is_empty() {
                    Title::Plugin
                } else {
                    Title::Label(slug.join("/"))
                };
                (format!("plugin:{}", root.to_lowercase()), title, 2)
            } else if skill.source_kind.as_deref() == Some("user")
                || !skill.dir_path.is_empty()
                || !skill.file_path.is_empty()
            {
                ("local".into(), Title::Local, 3)
            } else {
                ("unknown".into(), Title::Unknown, 4)
            };
        let sort = match &title {
            Title::Label(text) => text.to_lowercase(),
            _ => String::new(),
        };
        Self {
            key,
            title,
            order,
            sort,
            rows: vec![],
        }
    }
    fn compare(&self, other: &Self) -> Ordering {
        self.order
            .cmp(&other.order)
            .then_with(|| natural(&self.sort, &other.sort))
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    #[default]
    All,
    Central,
    Repository(String),
    Unassigned,
    Cli,
    Standalone,
}

#[derive(Default, Clone)]
pub struct View {
    pub source: Source,
    pub origin: Origin,
    pub query: String,
    pub sort: Sort,
    pub ascending: bool,
    pub grouped: bool,
}

pub struct Row {
    pub skill: SkillForAgent,
    pub link: LinkType,
    pub origin: InstallOrigin,
    pub plugin: bool,
    search: String,
    name: String,
    group: Group,
    installed: i64,
    updated: i64,
}

impl Row {
    fn new(skill: SkillForAgent) -> Self {
        let plugin = skill.source_kind.as_deref() == Some("plugin");
        let link = match skill.link_type.as_str() {
            "symlink" => LinkType::Symlink,
            "native" => LinkType::Native,
            _ => LinkType::Copy,
        };
        let origin = platform_origin(
            match skill.install_origin.as_str() {
                "central" => Some(InstallOrigin::Central),
                "standalone" => Some(InstallOrigin::Standalone),
                "skills_cli" => Some(InstallOrigin::SkillsCli),
                _ => None,
            },
            link,
        );
        let repo = skill.repository.as_ref();
        let search = [
            Some(&skill.id),
            Some(&skill.name),
            skill.description.as_ref(),
            repo.map(|r| &r.name),
            repo.and_then(|r| r.owner.as_ref()),
            repo.and_then(|r| r.repo.as_ref()),
            repo.and_then(|r| r.branch.as_ref()),
            repo.and_then(|r| r.url.as_ref()),
            skill.source_root.as_ref(),
            skill.source_path.as_ref(),
            Some(&skill.dir_path),
            Some(&skill.file_path),
        ]
        .into_iter()
        .flatten()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
        let name = skill.name.to_lowercase();
        let group = Group::for_skill(&skill, plugin);
        let installed = timestamp(
            skill
                .installed_at
                .as_ref()
                .or(skill.created_at.as_ref())
                .unwrap_or(&skill.scanned_at),
        )
        .unwrap_or_default();
        let updated =
            timestamp(skill.updated_at.as_ref().unwrap_or(&skill.scanned_at)).unwrap_or_default();
        Self {
            skill,
            link,
            origin,
            plugin,
            search,
            name,
            group,
            installed,
            updated,
        }
    }

    /// The name of the known source repository.
    pub fn repository_label(&self) -> Option<String> {
        self.repository().map(label)
    }

    fn repository(&self) -> Option<&SkillRepository> {
        self.skill.repository.as_ref().filter(|r| !r.is_unknown)
    }

    fn matches(&self, origin: &Origin) -> bool {
        match origin {
            Origin::All => true,
            Origin::Central => self.origin == InstallOrigin::Central,
            Origin::Cli => self.origin == InstallOrigin::SkillsCli,
            Origin::Standalone => self.origin == InstallOrigin::Standalone,
            Origin::Unassigned => {
                self.origin == InstallOrigin::Central && self.repository().is_none()
            }
            Origin::Repository(id) => {
                self.origin == InstallOrigin::Central
                    && self.repository().is_some_and(|repo| &repo.id == id)
            }
        }
    }
}

fn label(repo: &SkillRepository) -> String {
    if !repo.name.is_empty() {
        return repo.name.clone();
    }
    let slug = [repo.owner.as_deref(), repo.repo.as_deref()]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    if slug.is_empty() {
        repo.id.clone()
    } else {
        slug
    }
}

#[derive(Default)]
pub struct Navigation {
    pub total: usize,
    pub central: usize,
    pub cli: usize,
    pub standalone: usize,
    pub unassigned: usize,
    pub repos: Vec<(String, String, usize)>,
}

#[derive(Default)]
pub struct Projection {
    pub nav: Navigation,
    pub before_search: usize,
    pub visible: Vec<usize>,
    pub selectable: usize,
    pub groups: Vec<Group>,
    pub usage: HashMap<usize, LifetimeUsage>,
}

#[derive(Default)]
pub struct Rows {
    pub items: Vec<Row>,
    users: usize,
    plugins: usize,
    /// Calls in the last 30 days; `None` = could not be read.
    pub recent: Option<HashMap<String, i64>>,
    pub history: Option<HashMap<String, SkillUsageStat>>,
}

impl Rows {
    pub fn new(skills: Vec<SkillForAgent>) -> Self {
        let mut rows = Self::default();
        rows.items.reserve(skills.len());
        for skill in skills {
            match skill.source_kind.as_deref() {
                Some("user") => rows.users += 1,
                Some("plugin") => rows.plugins += 1,
                _ => {}
            }
            rows.items.push(Row::new(skill));
        }
        rows
    }

    /// Unknown sources belong to All alone, just as they do in the filter.
    pub fn counts(&self) -> [usize; 3] {
        [self.items.len(), self.users, self.plugins]
    }

    pub fn project(&self, view: &View) -> Projection {
        let mut page = Projection::default();
        let query = view.query.trim().to_lowercase();
        let mut repos = HashMap::new();
        let nav = &mut page.nav;
        for (i, row) in self.items.iter().enumerate() {
            if !match view.source {
                Source::All => true,
                Source::User => row.skill.source_kind.as_deref() == Some("user"),
                Source::Plugin => row.plugin,
            } {
                continue;
            }
            nav.total += 1;
            match row.origin {
                InstallOrigin::Central => {
                    nav.central += 1;
                    if let Some(repo) = row.repository() {
                        let entry = repos
                            .entry(&repo.id)
                            .or_insert_with(|| (repo.id.clone(), label(repo), 0));
                        entry.2 += 1;
                    } else {
                        nav.unassigned += 1;
                    }
                }
                InstallOrigin::SkillsCli => nav.cli += 1,
                InstallOrigin::Standalone => nav.standalone += 1,
            }
            if row.matches(&view.origin) {
                page.before_search += 1;
                if row.search.contains(&query) {
                    page.visible.push(i);
                    page.selectable += usize::from(writable(&row.skill));
                }
            }
        }
        nav.repos = repos.into_values().collect();
        nav.repos
            .sort_by(|a, b| natural(&a.1.to_lowercase(), &b.1.to_lowercase()).then(a.0.cmp(&b.0)));
        let stats: Vec<_> = self
            .history
            .as_ref()
            .map(|history| {
                self.items
                    .iter()
                    .map(|row| {
                        history
                            .get(&row.skill.name)
                            .map(|s| (s.count.max(0) as u64, s.last_used_ms.unwrap_or_default()))
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        page.visible.sort_by(|&i, &j| {
            let (a, b) = (&self.items[i], &self.items[j]);
            let order = match view.sort {
                Sort::Name => natural(&a.name, &b.name),
                Sort::Repository => a.group.compare(&b.group),
                Sort::Installed => a.installed.cmp(&b.installed),
                Sort::Updated => a.updated.cmp(&b.updated),
                Sort::Calls => stats.get(i).cmp(&stats.get(j)),
            };
            (if view.ascending {
                order
            } else {
                order.reverse()
            })
            .then_with(|| natural(&a.name, &b.name))
        });
        if view.grouped {
            let mut groups = HashMap::new();
            for &index in &page.visible {
                let group = &self.items[index].group;
                groups
                    .entry(&group.key)
                    .or_insert_with(|| group.clone())
                    .rows
                    .push(index);
            }
            page.groups = groups.into_values().collect();
            page.groups
                .sort_by(|a, b| a.compare(b).then_with(|| a.key.cmp(&b.key)));
        }
        if self.history.is_some() {
            let mut rank = |rows: &[usize]| {
                let mut order = rows.to_vec();
                order.sort_unstable_by_key(|&i| std::cmp::Reverse(stats[i]));
                let mut previous = None;
                let mut rank = None;
                for (position, index) in order.into_iter().enumerate() {
                    let stat = stats[index];
                    let count = stat.0;
                    if previous != Some(stat) {
                        rank = (count > 0).then_some(position as u32 + 1);
                        previous = Some(stat);
                    }
                    page.usage.insert(index, LifetimeUsage { rank, count });
                }
            };
            if view.grouped {
                for group in &page.groups {
                    rank(&group.rows);
                }
            } else {
                rank(&page.visible);
            }
        }
        page
    }
}

#[cfg(test)]
mod tests;
