use super::*;
use crate::views::marketplace::{Entry, Origin};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct CommunityState {
    pub results: Option<IpcResult<Vec<Entry>>>,
    pub loading: bool,
    serial: u64,
    pub installing: HashSet<String>,
    pub installed: HashMap<String, String>,
    pub latest: Option<String>,
}
impl MarketplaceModel {
    pub fn reconcile_installs(
        &mut self,
        library: &crate::models::central::library::Library,
        cx: &mut Context<Self>,
    ) {
        if library.target != self.target || self.community.installed.is_empty() {
            return;
        }
        let current = library
            .rows
            .iter()
            .map(|row| row.skill.id.as_str())
            .collect::<HashSet<_>>();
        let before = self.community.installed.len();
        self.community
            .installed
            .retain(|_, id| current.contains(id.as_str()));
        if before != self.community.installed.len() {
            if self
                .community
                .latest
                .as_ref()
                .is_some_and(|id| !current.contains(id.as_str()))
            {
                self.community.latest = None;
            }
            cx.notify();
        }
    }

    pub fn search(&mut self, query: String, cx: &mut Context<Self>) {
        self.community.serial += 1;
        let id = self.community.serial;
        self.community.results = None;
        self.community.loading = !query.trim().is_empty();
        cx.notify();
        if !self.community.loading {
            return;
        }
        self.run(
            Request::Search(query.trim().to_owned()),
            cx,
            move |m, result, _| {
                if id != m.community.serial {
                    return;
                }
                m.community.loading = false;
                m.community.results = Some(result.and_then(|r| match r {
                    Reply::Search(rows) => Ok(rows.into_iter().map(Entry::from).collect()),
                    _ => Err(task_error()),
                }));
            },
        );
    }
    pub fn install(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let key = entry.key();
        let request = match &entry.origin {
            Origin::Registry(key) => Request::InstallRegistry(key.clone(), entry.id),
            Origin::Community { .. } => Request::InstallCommunity(entry.repo, entry.id),
            _ => return,
        };
        if self.community.installed.contains_key(&key)
            || !self.community.installing.insert(key.clone())
        {
            return;
        }
        self.run(request, cx, move |m, reply, cx| {
            m.community.installing.remove(&key);
            match reply {
                Ok(Reply::Added(id)) => {
                    m.community.latest = Some(id.clone());
                    m.community.installed.insert(key, id);
                    cx.emit(Notice::Imported);
                    m.registries(cx);
                }
                Err(error) => cx.emit(Notice::Failed(error)),
                _ => {}
            }
        });
        cx.notify();
    }
}
