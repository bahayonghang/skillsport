use super::*;
use crate::views::usage::{targets, Target};
use skillport_core::services::usage::aggregate::{UnusedSkillEntry, UnusedSkillOrigin};
use std::collections::{HashMap, HashSet, VecDeque};

pub struct Unlink {
    pub name: String,
    pub central: bool,
    pub options: Vec<Target>,
    pub selected: HashSet<Install>,
    pub pending: VecDeque<Install>,
    pub errors: HashMap<Install, IpcError>,
    total: usize,
    central_id: Option<String>,
}
impl Unlink {
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }
    fn eligible(&self) -> impl Iterator<Item = Install> + '_ {
        self.options
            .iter()
            .filter(|o| o.disabled.is_none())
            .map(|o| o.id.clone())
    }
    fn sync(&mut self, report: &UnusedSkillsReport) -> bool {
        if self.busy() {
            return true;
        }
        let live = if self.central {
            report
                .central
                .iter()
                .find(|e| e.skill_id == self.central_id)
        } else {
            report.platforms.iter().find(|e| e.name == self.name)
        };
        let Some(item) = live else { return false };
        self.options = targets(item);
        let eligible = self.eligible().collect::<HashSet<_>>();
        self.selected.retain(|id| eligible.contains(id));
        true
    }
}

impl UsageModel {
    pub fn open_unlink(&mut self, item: &UnusedSkillEntry, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.dialog = Some(Unlink {
            name: item.name.clone(),
            central: item.origin == UnusedSkillOrigin::Central,
            central_id: item.skill_id.clone(),
            options: targets(item),
            selected: Default::default(),
            pending: Default::default(),
            errors: Default::default(),
            total: 0,
        });
        cx.notify()
    }
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.dialog.as_ref().is_some_and(|d| !d.busy()) {
            self.dialog = None;
            cx.notify()
        }
    }
    pub(super) fn sync_dialog(&mut self, report: &UnusedSkillsReport) {
        if self.dialog.as_mut().is_some_and(|d| !d.sync(report)) {
            self.dialog = None
        }
    }
    pub fn choose(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let Some(d) = self.dialog.as_mut().filter(|d| !d.busy()) else {
            return;
        };
        if let Some(index) = index {
            let Some(t) = d.options.get(index).filter(|o| o.disabled.is_none()) else {
                return;
            };
            if !d.selected.remove(&t.id) {
                d.selected.insert(t.id.clone());
            }
        } else if d.selected.len() == d.eligible().count() {
            d.selected.clear()
        } else {
            let all = d.eligible().collect();
            d.selected = all
        }
        cx.notify()
    }
    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self
            .dialog
            .as_mut()
            .filter(|d| !d.busy() && !d.selected.is_empty())
        else {
            return;
        };
        let mut ids = std::mem::take(&mut d.selected);
        let pending = d.eligible().filter(|id| ids.remove(id)).collect();
        d.pending = pending;
        d.total = d.pending.len();
        d.errors.clear();
        self.remove_next(cx);
        cx.notify()
    }
    fn remove_next(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self
            .dialog
            .as_ref()
            .and_then(|d| d.pending.front().cloned())
        else {
            return;
        };
        self.removal = Some(
            self.run(Request::Unlink(id.clone()), cx, move |m, result, cx| {
                let Some(d) = m.dialog.as_mut() else { return };
                d.pending.pop_front();
                if !matches!(result, Ok(Reply::Removed)) {
                    d.selected.insert(id.clone());
                    d.errors.insert(id, result.err().unwrap_or_else(task_error));
                }
                if d.busy() {
                    m.remove_next(cx);
                    return;
                }
                let failed = d.errors.len();
                let total = d.total;
                if failed == 0 {
                    m.dialog = None
                }
                cx.emit(Notice::Unlink { total, failed });
                m.read_unused(false, cx);
            }),
        );
    }
}
