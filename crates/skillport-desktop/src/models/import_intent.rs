//! `ImportIntentModel`: the 2.0 owner of the 1.x `importIntentStore`
//! (`.trellis/spec/frontend/import-intent-controller.md`).
//!
//! Every way into the GitHub import wizard (the Central launcher, the
//! Marketplace CTA, cold and warm `skillport://` links) opens it through
//! [`ImportIntentModel`]. Opening only prefills the source; it never starts a
//! preview or an import. Sources arrive as core [`ImportIntent`]s, which only
//! the core deep-link parser produces (normalized HTTPS GitHub URLs).

use gpui::Context;
use skillport_core::services::deep_link::ImportIntent;

/// Pending sources kept while a session is dirty (1.x: 8, FIFO).
pub const MAX_PENDING_SOURCES: usize = 8;

/// Result of [`ImportIntentSession::open`] (1.x `openImportIntent`; the 1.x
/// `"invalid"` case cannot occur because the source is already validated).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOutcome {
    Opened,
    Pending,
    Duplicate,
}

/// Pure wizard-open / source / branch / pending state.
#[derive(Debug, Default)]
pub struct ImportIntentSession {
    wizard_open: bool,
    source: String,
    branch: String,
    /// FIFO, at most [`MAX_PENDING_SOURCES`] (a `Vec`: tiny, and views
    /// read it as a slice).
    pending: Vec<String>,
    session_busy: bool,
}

impl ImportIntentSession {
    /// Open the wizard. `None` is the plain launcher; `Some` prefills the
    /// source unless the current session is dirty, in which case the source
    /// waits in the pending FIFO (deduplicated, oldest dropped past 8).
    pub fn open(&mut self, intent: Option<&ImportIntent>) -> OpenOutcome {
        let Some(intent) = intent else {
            self.wizard_open = true;
            return OpenOutcome::Opened;
        };
        let source = intent.source.as_str();
        if self.source == source || self.pending.iter().any(|queued| queued == source) {
            return OpenOutcome::Duplicate;
        }
        if self.is_dirty() {
            if self.pending.len() == MAX_PENDING_SOURCES {
                self.pending.remove(0);
            }
            self.pending.push(source.to_string());
            return OpenOutcome::Pending;
        }
        self.source = source.to_string();
        self.branch.clear();
        self.wizard_open = true;
        OpenOutcome::Opened
    }

    pub fn wizard_open(&self) -> bool {
        self.wizard_open
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Manual branch: presentation state only; the backend parses branches.
    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn pending(&self) -> &[String] {
        &self.pending
    }

    pub fn set_source(&mut self, source: &str) {
        self.source = source.to_string();
    }

    pub fn set_branch(&mut self, branch: &str) {
        self.branch = branch.to_string();
    }

    /// Set by the import flow while a preview, import, result or error exists
    /// (1.x read these from `marketplaceStore.githubImport`).
    pub fn set_session_busy(&mut self, busy: bool) {
        self.session_busy = busy;
    }

    pub fn close_wizard(&mut self) {
        self.wizard_open = false;
    }

    /// Open the oldest pending source. A no-op while the wizard is open: the
    /// user closes the current import first.
    pub fn consume_pending(&mut self) -> bool {
        if self.wizard_open {
            return false;
        }
        if self.pending.is_empty() {
            return false;
        }
        let source = self.pending.remove(0);
        self.reset_session();
        self.source = source;
        self.wizard_open = true;
        true
    }

    pub fn discard_pending(&mut self) {
        if !self.pending.is_empty() {
            self.pending.remove(0);
        }
    }

    /// Clear the GitHub session (source, branch, preview/import state).
    pub fn reset_session(&mut self) {
        self.source.clear();
        self.branch.clear();
        self.session_busy = false;
    }

    fn is_dirty(&self) -> bool {
        !self.source.trim().is_empty() || !self.branch.trim().is_empty() || self.session_busy
    }
}

/// The GPUI entity around [`ImportIntentSession`]; views observe it.
#[derive(Default)]
pub struct ImportIntentModel {
    session: ImportIntentSession,
}

impl ImportIntentModel {
    pub fn session(&self) -> &ImportIntentSession {
        &self.session
    }

    /// A validated deep-link intent from the core queue.
    pub fn deliver(&mut self, intent: &ImportIntent, cx: &mut Context<Self>) -> OpenOutcome {
        let outcome = self.session.open(Some(intent));
        if outcome != OpenOutcome::Duplicate {
            cx.notify();
        }
        outcome
    }

    /// The Central / Marketplace launcher (no source).
    pub fn open_launcher(&mut self, cx: &mut Context<Self>) {
        self.session.open(None);
        cx.notify();
    }

    pub fn edit(&mut self, source: &str, branch: &str, cx: &mut Context<Self>) {
        self.session.set_source(source);
        self.session.set_branch(branch);
        cx.notify();
    }

    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.session.set_session_busy(busy);
        cx.notify();
    }

    /// Close and reset before another queued source can be opened.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.session.close_wizard();
        self.session.reset_session();
        cx.notify();
    }

    pub fn consume_pending(&mut self, cx: &mut Context<Self>) {
        if self.session.consume_pending() {
            cx.notify();
        }
    }

    pub fn discard_pending(&mut self, cx: &mut Context<Self>) {
        self.session.discard_pending();
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
