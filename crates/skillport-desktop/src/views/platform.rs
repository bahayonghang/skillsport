//! Platform rows. The tab limits the navigation counts, while origin and
//! free text narrow only the result list.
use super::central::{natural, query::timestamp};
use crate::ui::skill_card::{platform_origin, InstallOrigin, LifetimeUsage, LinkType};
use skillport_core::db::{SkillForAgent, SkillRepository, SkillRepositoryWithStats};
use skillport_core::services::usage::refresh_page::SkillUsageStat;
use std::cmp::Ordering;
use std::collections::HashMap;
mod batch;
pub use batch::{writable, Batch};

/// The two tabs of the page. [`writable`] alone decides which one holds a row,
/// so each observed row is in exactly one of them.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Manageable,
    ReadOnly,
}

impl Tab {
    pub const ALL: [Self; 2] = [Self::Manageable, Self::ReadOnly];

    pub fn other(self) -> Self {
        match self {
            Self::Manageable => Self::ReadOnly,
            Self::ReadOnly => Self::Manageable,
        }
    }

    fn holds(self, row: &Row) -> bool {
        writable(&row.skill) == (self == Self::Manageable)
    }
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

/// The plugin package a read-only skill comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// One package keeps its key across cached versions.
    pub key: String,
    /// `None` when the source folder is not known.
    pub label: Option<String>,
}

impl Package {
    fn new(root: &str) -> Self {
        let parts: Vec<_> = root
            .split(['\\', '/'])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        let cached = parts
            .windows(4)
            .find(|w| w[..2] == ["plugins", "cache"])
            .map(|w| w[2..].join("/"));
        let key = cached.as_deref().unwrap_or(root).to_lowercase();
        let label = cached.or_else(|| {
            let tail = &parts[parts.len().saturating_sub(2)..];
            (!tail.is_empty()).then(|| tail.join("/"))
        });
        Self { key, label }
    }
}

impl Group {
    fn for_skill(skill: &SkillForAgent, plugin: bool) -> Self {
        let (key, title, order) =
            if let Some(repo) = skill.repository.as_ref().filter(|r| !r.is_unknown) {
                (format!("repo:{}", repo.id), Title::Label(label(repo)), 1)
            } else if plugin {
                let root = skill.source_root.as_deref().unwrap_or_default();
                let title = Package::new(root).label.map_or(Title::Plugin, Title::Label);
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
    /// A [`Package`] key.
    Package(String),
    /// Read-only, but not from a plugin.
    OtherReadOnly,
}

#[derive(Default, Clone)]
pub struct View {
    pub tab: Tab,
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
    /// `None` = not a plugin skill.
    pub package: Option<Package>,
    search: String,
    name: String,
    group: Group,
    installed: i64,
    updated: i64,
}

impl Row {
    fn new(skill: SkillForAgent) -> Self {
        let package = (skill.source_kind.as_deref() == Some("plugin"))
            .then(|| Package::new(skill.source_root.as_deref().unwrap_or_default()));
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
        let group = Group::for_skill(&skill, package.is_some());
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
            package,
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
            Origin::Package(key) => self.package.as_ref().is_some_and(|p| &p.key == key),
            Origin::OtherReadOnly => self.package.is_none() && !writable(&self.skill),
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
    /// Repositories of Central installs, named as on the cards and in name order.
    pub repos: Vec<SkillRepositoryWithStats>,
    /// Plugin packages in name order.
    pub packages: Vec<(Package, usize)>,
    pub other_read_only: usize,
}

#[derive(Default)]
pub struct Projection {
    /// The tab these results belong to.
    pub tab: Tab,
    pub nav: Navigation,
    pub visible: Vec<usize>,
    /// Matches of the search in the other tab; zero without a search.
    pub other_tab: usize,
    pub groups: Vec<Group>,
    pub usage: HashMap<usize, LifetimeUsage>,
}

#[derive(Default)]
pub struct Rows {
    pub items: Vec<Row>,
    /// Calls in the last 30 days; `None` = could not be read.
    pub recent: Option<HashMap<String, i64>>,
    pub history: Option<HashMap<String, SkillUsageStat>>,
}

impl Rows {
    pub fn new(skills: Vec<SkillForAgent>) -> Self {
        Self {
            items: skills.into_iter().map(Row::new).collect(),
            ..Self::default()
        }
    }

    /// Rows per tab, in the order of [`Tab::ALL`].
    pub fn counts(&self) -> [usize; 2] {
        Tab::ALL.map(|tab| self.items.iter().filter(|row| tab.holds(row)).count())
    }

    /// Whether every read-only row comes from a plugin.
    pub fn read_only_is_plugins(&self) -> bool {
        !self
            .items
            .iter()
            .any(|row| row.matches(&Origin::OtherReadOnly))
    }

    /// Leave a tab or an origin that has no rows any more.
    pub fn settle(&self, view: &mut View) {
        if view.tab == Tab::ReadOnly && self.counts()[1] == 0 {
            view.tab = Tab::Manageable;
            view.origin = Origin::All;
        }
        if !self
            .items
            .iter()
            .any(|row| view.tab.holds(row) && row.matches(&view.origin))
        {
            view.origin = Origin::All;
        }
    }

    pub fn project(&self, view: &View) -> Projection {
        let mut page = Projection {
            tab: view.tab,
            ..Projection::default()
        };
        let query = view.query.trim().to_lowercase();
        let mut repos = HashMap::new();
        let mut packages = HashMap::new();
        let nav = &mut page.nav;
        for (i, row) in self.items.iter().enumerate() {
            if !view.tab.holds(row) {
                page.other_tab += usize::from(!query.is_empty() && row.search.contains(&query));
                continue;
            }
            nav.total += 1;
            if let Some(package) = &row.package {
                packages.entry(&package.key).or_insert((package, 0)).1 += 1;
            } else if view.tab == Tab::ReadOnly {
                nav.other_read_only += 1;
            }
            match row.origin {
                InstallOrigin::Central => {
                    nav.central += 1;
                    if let Some(repo) = row.repository() {
                        let stats: &mut SkillRepositoryWithStats = repos
                            .entry(&repo.id)
                            .or_insert_with(|| SkillRepositoryWithStats {
                                repository: SkillRepository {
                                    name: label(repo),
                                    ..repo.clone()
                                },
                                skill_count: 0,
                                unknown_skill_count: 0,
                            });
                        stats.skill_count += 1;
                    } else {
                        nav.unassigned += 1;
                    }
                }
                InstallOrigin::SkillsCli => nav.cli += 1,
                InstallOrigin::Standalone => nav.standalone += 1,
            }
            if row.matches(&view.origin) && row.search.contains(&query) {
                page.visible.push(i);
            }
        }
        nav.repos = repos.into_values().collect();
        nav.repos.sort_by(|a, b| {
            let (a, b) = (&a.repository, &b.repository);
            natural(&a.name.to_lowercase(), &b.name.to_lowercase()).then(a.id.cmp(&b.id))
        });
        nav.packages = packages
            .into_values()
            .map(|(package, count)| (package.clone(), count))
            .collect();
        nav.packages.sort_by(|(a, _), (b, _)| {
            let name = |p: &Package| p.label.as_deref().unwrap_or_default().to_lowercase();
            natural(&name(a), &name(b)).then(a.key.cmp(&b.key))
        });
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
