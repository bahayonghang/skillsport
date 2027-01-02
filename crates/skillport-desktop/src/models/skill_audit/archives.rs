//! Skill Archive History async operations on [`SkillAuditModel`].

use gpui::Context;
use skillport_core::services::skill_audit::SkillArchiveRecord;

use super::SkillAuditModel;
use crate::{bridge::spawn_core, i18n::format_backend_error, models::core_future::task_error};

/// Load lifecycle of `<app_data_dir>/archive/skills/` records.
#[derive(Debug, Clone)]
pub enum ArchivesState {
    Idle,
    Loading,
    Ready(Vec<SkillArchiveRecord>),
    Error(String),
}

/// One-shot archive completion event for toast feedback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveNotice {
    Restored { skill_name: String },
    Trashed { skill_name: String },
}

impl SkillAuditModel {
    pub fn archives_state(&self) -> &ArchivesState {
        &self.archives
    }

    pub fn archives(&self) -> Option<&[SkillArchiveRecord]> {
        match &self.archives {
            ArchivesState::Ready(list) => Some(list.as_slice()),
            _ => None,
        }
    }

    pub fn archive_busy_id(&self) -> Option<&str> {
        self.archive_busy_id.as_deref()
    }

    pub fn archive_error(&self) -> Option<&str> {
        self.archive_error.as_deref()
    }

    pub fn take_archive_notice(&mut self) -> Option<ArchiveNotice> {
        self.archive_notice.take()
    }

    pub fn load_archives(&mut self, cx: &mut Context<Self>) {
        if !self.is_local {
            return;
        }
        self.archive_generation = self.archive_generation.wrapping_add(1);
        let gen = self.archive_generation;
        if !matches!(self.archives, ArchivesState::Ready(_)) {
            self.archives = ArchivesState::Loading;
        }
        let future = spawn_core(cx, self.source.list_archives());
        self.archive_task = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.archive_generation != gen || !m.is_local {
                    return;
                }
                m.archive_task = None;
                m.archives = match reply {
                    Ok(list) => ArchivesState::Ready(list),
                    Err(err) => ArchivesState::Error(format_backend_error(&err).to_string()),
                };
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn clear_archive_error(&mut self, cx: &mut Context<Self>) {
        if self.archive_error.take().is_some() {
            cx.notify();
        }
    }

    pub fn restore_archive(
        &mut self,
        archive_id: String,
        skill_name: String,
        cx: &mut Context<Self>,
    ) {
        if !self.is_local || self.archive_busy_id.is_some() {
            return;
        }
        let gen = self.archive_generation;
        self.archive_busy_id = Some(archive_id.clone());
        self.archive_error = None;
        let future = spawn_core(cx, self.source.restore_archive(archive_id));
        self.archive_mutation_task = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.archive_generation != gen || !m.is_local {
                    return;
                }
                m.archive_mutation_task = None;
                m.archive_busy_id = None;
                match reply {
                    Ok(_) => {
                        m.archive_error = None;
                        m.archive_notice = Some(ArchiveNotice::Restored { skill_name });
                        m.load_archives(cx);
                        m.scan(cx);
                    }
                    Err(err) => {
                        m.archive_error = Some(format_backend_error(&err).to_string());
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn trash_archive(
        &mut self,
        archive_id: String,
        skill_name: String,
        cx: &mut Context<Self>,
    ) {
        if !self.is_local || self.archive_busy_id.is_some() {
            return;
        }
        let gen = self.archive_generation;
        self.archive_busy_id = Some(archive_id.clone());
        self.archive_error = None;
        let future = spawn_core(cx, self.source.trash_archive(archive_id));
        self.archive_mutation_task = Some(cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.archive_generation != gen || !m.is_local {
                    return;
                }
                m.archive_mutation_task = None;
                m.archive_busy_id = None;
                match reply {
                    Ok(()) => {
                        m.archive_error = None;
                        m.archive_notice = Some(ArchiveNotice::Trashed { skill_name });
                        m.load_archives(cx);
                    }
                    Err(err) => {
                        m.archive_error = Some(format_backend_error(&err).to_string());
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
