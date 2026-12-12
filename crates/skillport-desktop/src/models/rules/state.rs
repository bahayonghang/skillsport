//! Local Rules session. Commands carry immutable snapshots of the user's decision.
use super::{
    drafts::Drafts,
    pending::{Job, Pending, Ticket},
};
use skillport_core::services::rules::*;

#[derive(Clone)]
pub enum Command {
    Create {
        name: String,
        description: String,
        body: String,
    },
    Delete {
        name: String,
        revision: String,
    },
    Recover(String),
    Preview,
    Import(Vec<RuleImportEntry>),
    List,
    Read(String),
    Toggle {
        name: String,
        tool: RuleTool,
        enabled: bool,
        fingerprint: Option<String>,
    },
    Save {
        name: String,
        revision: String,
        body: String,
    },
}
pub enum Reply {
    Created(RuleDetail),
    Deleted,
    Recovered,
    Preview(RulesImportPreview),
    Imported(RulesImportResult),
    List(RulesSnapshot),
    Read(RuleDetail),
    Saved(RuleDetail),
    Toggled(RuleDetail),
}
pub(crate) struct Request {
    pub ticket: Ticket,
    pub command: Command,
}

#[derive(Default)]
pub(crate) struct State {
    pub preview: Option<RulesImportPreview>,
    pub chosen: std::collections::BTreeSet<usize>,
    pub import_result: Option<RulesImportResult>,
    pub pending: Pending,
    pub reload_required: bool,
    pub snapshot: Option<RulesSnapshot>,
    pub detail: Option<RuleDetail>,
    pub error: Option<String>,
    selected: Option<String>,
    pub drafts: Drafts,
    switching: Option<String>,
}

impl State {
    pub fn set_target(&mut self, id: Option<&str>) -> Option<Request> {
        if !self.pending.set_target(id) {
            return None;
        }
        self.reload_required = false;
        self.preview = None;
        self.chosen.clear();
        self.import_result = None;
        self.snapshot = None;
        self.switching = None;
        self.detail = None;
        self.error = None;
        self.load()
    }

    fn request(&mut self, job: Job, command: Command) -> Option<Request> {
        if self.reload_required && !matches!(job, Job::Read | Job::List) {
            return None;
        }
        let ticket = self.pending.start(job)?;
        self.error = None;
        Some(Request { ticket, command })
    }

    pub fn load(&mut self) -> Option<Request> {
        self.request(Job::List, Command::List)
    }

    pub fn select(&mut self, name: &str) -> Option<Request> {
        if self.dirty() {
            return None;
        }
        let req = self.request(Job::Read, Command::Read(name.to_owned()))?;
        self.selected = Some(name.into());
        self.detail = None;
        Some(req)
    }

    pub fn body(&self) -> Option<&str> {
        let d = self.detail.as_ref()?;
        Some(
            self.drafts
                .get(&d.name)
                .map_or(&d.body, |draft| &draft.body),
        )
    }

    pub fn editable(&self) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|d| d.compatibility == RuleCompatibility::Supported)
    }

    pub fn edit(&mut self, body: String) {
        if !self.editable() {
            return;
        }
        if let Some(d) = &self.detail {
            self.drafts.edit(&d.name, &d.body, &d.revision, body);
        }
    }
    pub fn dirty(&self) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|d| self.drafts.dirty(&d.name))
    }
    pub fn disk_changed(&self) -> bool {
        self.detail.as_ref().is_some_and(|d| {
            self.drafts
                .get(&d.name)
                .is_some_and(|draft| draft.dirty() && draft.revision != d.revision)
        })
    }
    pub fn save(&mut self, next: Option<String>) -> Option<Request> {
        if !self.editable() || !self.dirty() {
            return None;
        }
        let name = self.detail.as_ref()?.name.clone();
        let draft = self.drafts.get(&name)?;
        let req = self.request(
            Job::Write,
            Command::Save {
                name,
                body: draft.body.clone(),
                revision: draft.revision.clone(),
            },
        )?;
        self.switching = next;
        Some(req)
    }
    pub fn create(&mut self, name: String, description: String, body: String) -> Option<Request> {
        if name.trim().is_empty() {
            return None;
        }
        self.request(
            Job::Write,
            Command::Create {
                name: name.trim().into(),
                description,
                body,
            },
        )
    }
    pub fn delete(&mut self) -> Option<Request> {
        let d = self.detail.as_ref()?;
        self.request(
            Job::Write,
            Command::Delete {
                name: d.name.clone(),
                revision: d.revision.clone(),
            },
        )
    }
    pub fn recover(&mut self, id: &str) -> Option<Request> {
        self.snapshot
            .as_ref()?
            .recovery_operations
            .iter()
            .find(|o| o.operation_id == id)?;
        self.request(Job::Write, Command::Recover(id.into()))
    }

    pub fn preview(&mut self) -> Option<Request> {
        let request = self.request(Job::Write, Command::Preview)?;
        self.preview = None;
        self.chosen.clear();
        self.import_result = None;
        Some(request)
    }

    pub fn import(&mut self) -> Option<Request> {
        let preview = self.preview.as_ref()?;
        let entries: Vec<_> = self
            .chosen
            .iter()
            .filter_map(|i| preview.entries.get(*i))
            .filter(|e| matches!(e.status, RuleImportStatus::New | RuleImportStatus::Same))
            .map(|e| RuleImportEntry {
                name: e.name.clone(),
                source_fingerprints: e.source_fingerprints.clone(),
            })
            .collect();
        if entries.is_empty() {
            return None;
        }
        self.request(Job::Write, Command::Import(entries))
    }

    pub fn matches(&self, query: &str) -> Vec<usize> {
        let q = query.to_lowercase();
        let Some(s) = &self.snapshot else {
            return vec![];
        };
        s.rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                (q.is_empty()
                    || r.name.to_lowercase().contains(&q)
                    || r.title.to_lowercase().contains(&q))
                .then_some(i)
            })
            .collect()
    }

    pub fn tool_job(tool: RuleTool) -> Job {
        match tool {
            RuleTool::ClaudeCode => Job::Claude,
            RuleTool::Omp => Job::Omp,
        }
    }

    pub fn toggle(&mut self, tool: RuleTool, confirmed: Option<&str>) -> Option<Request> {
        if !self.editable() {
            return None;
        }
        let d = self.detail.as_ref()?;
        let status = d.targets.iter().find(|t| t.tool == tool)?;
        let enabled = match status.state {
            RuleTargetState::Absent if confirmed.is_none() => true,
            RuleTargetState::Linked if confirmed.is_none() => false,
            RuleTargetState::NativeEquivalent
                if confirmed.is_some() && status.fingerprint.as_deref() == confirmed =>
            {
                true
            }
            _ => return None,
        };
        self.request(
            Self::tool_job(tool),
            Command::Toggle {
                name: d.name.clone(),
                tool,
                enabled,
                fingerprint: confirmed.map(str::to_owned),
            },
        )
    }

    fn replace_detail(&mut self, d: RuleDetail) {
        if !self.drafts.dirty(&d.name) {
            self.drafts.discard(&d.name);
        }
        if let Some(row) = self
            .snapshot
            .as_mut()
            .and_then(|s| s.rules.iter_mut().find(|r| r.name == d.name))
        {
            row.title = d.title.clone();
            row.description = d.description.clone();
            row.bytes = d.bytes;
            row.revision = d.revision.clone();
            row.compatibility = d.compatibility;
            row.targets = d.targets.clone();
        }
        self.detail = Some(d);
    }

    pub fn finish(&mut self, req: Request, result: Result<Reply, String>) -> Option<Request> {
        if !self.pending.complete(req.ticket) {
            return None;
        }
        match result {
            Err(code) => {
                if matches!(
                    req.command,
                    Command::Read(_)
                        | Command::Toggle { .. }
                        | Command::Delete { .. }
                        | Command::Recover(_)
                ) {
                    self.reload_required = true;
                }
                self.switching = None;
                self.error = Some(code);
            }
            Ok(Reply::Toggled(mut d)) => {
                if let Command::Toggle { tool, .. } = req.command {
                    // Parallel replies can arrive out of order. Only merge the requested tool.
                    if let Some(old) = &self.detail {
                        for target in d.targets.iter_mut().filter(|t| t.tool != tool) {
                            if let Some(other) = old.targets.iter().find(|o| o.tool == target.tool)
                            {
                                *target = other.clone();
                            }
                        }
                    }
                }
                self.replace_detail(d);
            }
            Ok(Reply::Saved(d)) => {
                if let Command::Save { body, .. } = req.command {
                    self.drafts.saved(&d.name, &body, &d.body, &d.revision);
                    self.replace_detail(d);
                    if let Some(next) = self.switching.take() {
                        return self.select(&next);
                    }
                }
            }
            Ok(Reply::Created(d)) => {
                self.selected = Some(d.name.clone());
                self.detail = Some(d);
                self.reload_required = true;
                return self.load();
            }
            Ok(Reply::Deleted | Reply::Recovered) => {
                if let Command::Delete { name, .. } = req.command {
                    self.drafts.discard(&name);
                    self.selected = None;
                    self.detail = None;
                }
                self.reload_required = true;
                return self.load();
            }
            Ok(Reply::Preview(data)) => {
                self.chosen = data
                    .entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| (e.status == RuleImportStatus::New).then_some(i))
                    .collect();
                self.preview = Some(data);
            }
            Ok(Reply::Imported(result)) => {
                self.preview = None;
                self.import_result = Some(result);
                self.reload_required = true;
                return self.load();
            }
            Ok(Reply::Read(detail)) => self.replace_detail(detail),
            Ok(Reply::List(data)) => {
                let name = data
                    .rules
                    .iter()
                    .find(|r| Some(&r.name) == self.selected.as_ref())
                    .or_else(|| data.rules.first())
                    .map(|r| r.name.clone());
                self.reload_required = false;
                self.snapshot = Some(data);
                self.detail = None;
                return self.select(&name?);
            }
        }
        None
    }
}
