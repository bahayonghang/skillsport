use super::*;
use crate::views::marketplace::{registry_repo, Entry, Origin};
use std::collections::HashMap;

#[derive(Default)]
pub struct Directory {
    pub cache: HashMap<String, Vec<Entry>>,
    pub errors: HashMap<String, IpcError>,
    pending: HashMap<String, u64>,
    serial: u64,
}
impl Directory {
    pub fn loading(&self, repo: &str) -> bool {
        self.pending.contains_key(repo)
    }
}
impl MarketplaceModel {
    pub fn browse(&mut self, repo: String, force: bool, cx: &mut Context<Self>) {
        let d = &mut self.directory;
        if !force && (d.loading(&repo) || d.cache.contains_key(&repo)) {
            return;
        }
        d.serial += 1;
        let id = d.serial;
        d.errors.remove(&repo);
        d.pending.insert(repo.clone(), id);
        cx.notify();
        if let Some(r) = self.registries.iter().find(|r| {
            r.is_enabled && registry_repo(&r.url).is_some_and(|key| key.eq_ignore_ascii_case(&repo))
        }) {
            self.run(Request::Cached(r.id.clone()), cx, move |m, result, cx| {
                if m.directory.pending.get(&repo) != Some(&id) {
                    return;
                }
                match result {
                    Ok(Reply::Cached(rows)) if !rows.is_empty() => {
                        let entries = rows
                            .into_iter()
                            .map(|s| Entry {
                                id: s
                                    .id
                                    .rsplit_once("::")
                                    .map(|(_, id)| id)
                                    .unwrap_or(&s.id)
                                    .to_owned(),
                                name: s.name,
                                repo: repo.clone(),
                                publisher: repo.clone(),
                                description: s.description.unwrap_or_default(),
                                tags: vec![],
                                installed: s.is_installed,
                                origin: Origin::Registry(s.id),
                            })
                            .collect();
                        m.directory.cache.insert(repo.clone(), entries);
                        m.directory.pending.remove(&repo);
                    }
                    Err(e) => {
                        m.directory.pending.remove(&repo);
                        m.directory.errors.insert(repo, e);
                    }
                    _ => m.read_repo(repo, id, cx),
                }
            });
        } else {
            self.read_repo(repo, id, cx)
        }
    }
    fn read_repo(&mut self, repo: String, id: u64, cx: &mut Context<Self>) {
        let input = PreviewInput::new(&format!("https://github.com/{repo}"), "");
        self.run(Request::Preview(input), cx, move |m, result, _| {
            if m.directory.pending.get(&repo) != Some(&id) {
                return;
            }
            m.directory.pending.remove(&repo);
            match result {
                Ok(Reply::Preview(snapshot)) => {
                    let entries = snapshot
                        .data
                        .skills
                        .iter()
                        .map(|s| Entry {
                            id: s.skill_id.clone(),
                            name: s.skill_name.clone(),
                            repo: repo.clone(),
                            publisher: repo.clone(),
                            description: s.description().unwrap_or_default().to_owned(),
                            tags: vec![],
                            installed: false,
                            origin: Origin::GitHub(s.source_path.clone()),
                        })
                        .collect();
                    m.directory.cache.insert(repo, entries);
                }
                Err(e) => {
                    m.directory.errors.insert(repo, e);
                }
                _ => {}
            }
        });
    }
}
