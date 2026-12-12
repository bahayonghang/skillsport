//! Integrations: the app-wide GitHub PAT and the AI provider (1.x
//! `settingsStore` PAT actions and `settingsStore.aiSlice.ts`).
//!
//! The PAT and the AI key are write-only: a typed value goes straight to
//! `set_github_pat` / `set_ai_api_key` (the `SecretStore`) and only the
//! returned status is kept. Provider fields save as soon as they are
//! committed, so there is no pending batch to flush before a test or a
//! provider switch.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity};
use skillport_core::ipc_error::IpcError;
use skillport_core::operations::marketplace::AiConnectionTestResult;
use skillport_core::services::github_import::GitHubPatTestResult;

use super::{run, Load, SecretStatus, SettingsDataSource};
use crate::views::settings::ai::{self, AiForm, TagPacing};

/// A PAT test in flight or its result.
#[derive(Debug, Clone, Default)]
pub enum PatTest {
    #[default]
    Idle,
    Testing,
    Done(GitHubPatTestResult),
}

/// An AI connection test in flight or its result.
#[derive(Debug, Clone, Default)]
pub enum AiTest {
    #[default]
    Idle,
    Testing,
    Done(AiConnectionTestResult),
}

type Values = HashMap<String, Option<String>>;

pub struct IntegrationsModel {
    source: Arc<dyn SettingsDataSource>,
    load: Load,
    pat: Option<SecretStatus>,
    pat_busy: bool,
    pat_test: PatTest,
    raw: Values,
    form: AiForm,
    pacing: TagPacing,
    ai_key: Option<SecretStatus>,
    ai_busy: bool,
    ai_test: AiTest,
    last_error: Option<IpcError>,
}

impl IntegrationsModel {
    pub fn create(source: Arc<dyn SettingsDataSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            source,
            load: Load::Idle,
            pat: None,
            pat_busy: false,
            pat_test: PatTest::Idle,
            raw: Values::new(),
            form: AiForm::default(),
            pacing: TagPacing::default(),
            ai_key: None,
            ai_busy: false,
            ai_test: AiTest::Idle,
            last_error: None,
        })
    }

    pub fn load(&self) -> &Load {
        &self.load
    }

    pub fn pat(&self) -> Option<&SecretStatus> {
        self.pat.as_ref()
    }

    pub fn pat_busy(&self) -> bool {
        self.pat_busy || matches!(self.pat_test, PatTest::Testing)
    }

    pub fn pat_test(&self) -> &PatTest {
        &self.pat_test
    }

    pub fn form(&self) -> &AiForm {
        &self.form
    }

    pub fn pacing(&self) -> TagPacing {
        self.pacing
    }

    pub fn ai_key(&self) -> Option<&SecretStatus> {
        self.ai_key.as_ref()
    }

    pub fn ai_busy(&self) -> bool {
        self.ai_busy || matches!(self.ai_test, AiTest::Testing)
    }

    pub fn ai_test(&self) -> &AiTest {
        &self.ai_test
    }

    pub fn last_error(&self) -> Option<&IpcError> {
        self.last_error.as_ref()
    }

    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.load == Load::Idle {
            self.reload(cx);
        }
    }

    /// PAT status, the AI settings and the active provider's key status in
    /// one pass (1.x `loadGitHubPat` + `loadAiSettings`).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        let source = self.source.clone();
        let read = Box::pin(async move {
            let pat = source.github_pat().await?;
            let raw = source.settings(ai::read_keys()).await?;
            let form = AiForm::from_values(&raw);
            let key = source.ai_key(form.provider.clone()).await?;
            Ok((pat, raw, key))
        });
        run(cx, read, |model: &mut Self, result, _| match result {
            Ok((pat, raw, key)) => {
                model.pat = Some(pat.into());
                model.form = AiForm::from_values(&raw);
                model.pacing = TagPacing::from_values(&raw);
                model.raw = raw;
                model.ai_key = Some(key.into());
                model.load = Load::Ready;
            }
            Err(error) => model.load = Load::Failed(error),
        });
        cx.notify();
    }

    // ── GitHub PAT ────────────────────────────────────────────────────

    /// Store a new token (replacing any saved one). The value is moved into
    /// the request and not kept.
    pub fn save_pat(&mut self, value: String, cx: &mut Context<Self>) {
        if value.trim().is_empty() || self.pat_busy() {
            return;
        }
        self.begin_pat();
        run(cx, self.source.set_github_pat(value), Self::finish_pat);
        cx.notify();
    }

    pub fn clear_pat(&mut self, cx: &mut Context<Self>) {
        if self.pat_busy() {
            return;
        }
        self.begin_pat();
        run(cx, self.source.clear_github_pat(), Self::finish_pat);
        cx.notify();
    }

    fn begin_pat(&mut self) {
        self.pat_busy = true;
        self.pat_test = PatTest::Idle;
        self.last_error = None;
    }

    fn finish_pat(
        &mut self,
        result: Result<skillport_core::services::github_import::GitHubPatState, IpcError>,
        _: &mut Context<Self>,
    ) {
        self.pat_busy = false;
        match result {
            Ok(state) => self.pat = Some(state.into()),
            Err(error) => self.last_error = Some(error),
        }
    }

    pub fn test_pat(&mut self, cx: &mut Context<Self>) {
        if self.pat_busy() {
            return;
        }
        self.pat_test = PatTest::Testing;
        self.last_error = None;
        run(
            cx,
            self.source.test_github_pat(),
            |model: &mut Self, result, _| match result {
                Ok(outcome) => model.pat_test = PatTest::Done(outcome),
                Err(error) => {
                    model.pat_test = PatTest::Idle;
                    model.last_error = Some(error);
                }
            },
        );
        cx.notify();
    }

    // ── AI provider ───────────────────────────────────────────────────

    /// Keep the saved values until the operation succeeds. A connection
    /// test and a provider switch must both see the committed configuration.
    pub fn set_form(&mut self, form: AiForm, cx: &mut Context<Self>) {
        if form == self.form || self.ai_busy() {
            return;
        }
        self.ai_test = AiTest::Idle;
        self.save(form.to_values(), cx);
    }

    pub fn switch_provider(&mut self, id: &str, cx: &mut Context<Self>) {
        if id != self.form.provider && ai::provider(id).is_some() {
            self.set_form(AiForm::for_provider(&self.raw, id), cx);
        }
    }

    pub fn set_pacing(&mut self, pacing: TagPacing, cx: &mut Context<Self>) {
        if pacing != self.pacing && !self.ai_busy() {
            self.save(pacing.to_values(), cx);
        }
    }

    fn save(&mut self, values: Vec<(String, String)>, cx: &mut Context<Self>) {
        self.ai_busy = true;
        self.last_error = None;
        let writes: HashMap<String, String> = values.iter().cloned().collect();
        run(
            cx,
            self.source.set_settings(writes),
            move |model: &mut Self, result, cx| {
                model.ai_busy = false;
                if let Err(error) = result {
                    model.last_error = Some(error);
                    return;
                }
                for (key, value) in values {
                    model.raw.insert(key, Some(value));
                }
                let previous = model.form.provider.clone();
                model.form = AiForm::from_values(&model.raw);
                model.pacing = TagPacing::from_values(&model.raw);
                if model.form.provider != previous {
                    model.ai_key = None;
                    model.ai_busy = true;
                    run(
                        cx,
                        model.source.ai_key(model.form.provider.clone()),
                        Self::finish_key,
                    );
                }
            },
        );
        cx.notify();
    }

    /// Store a key for the current provider; the value is not kept.
    pub fn save_ai_key(&mut self, value: String, cx: &mut Context<Self>) {
        if value.trim().is_empty() || self.ai_busy() {
            return;
        }
        self.ai_busy = true;
        self.ai_test = AiTest::Idle;
        self.last_error = None;
        let provider = self.form.provider.clone();
        run(
            cx,
            self.source.set_ai_key(provider, value),
            Self::finish_key,
        );
        cx.notify();
    }

    pub fn clear_ai_key(&mut self, cx: &mut Context<Self>) {
        if self.ai_busy() {
            return;
        }
        self.ai_busy = true;
        self.ai_test = AiTest::Idle;
        self.last_error = None;
        let provider = self.form.provider.clone();
        run(cx, self.source.clear_ai_key(provider), Self::finish_key);
        cx.notify();
    }

    fn finish_key(
        &mut self,
        result: Result<skillport_core::services::ai_provider::AiApiKeyState, IpcError>,
        _: &mut Context<Self>,
    ) {
        self.ai_busy = false;
        match result {
            Ok(state) if state.provider == self.form.provider => self.ai_key = Some(state.into()),
            Ok(_) => {}
            Err(error) => self.last_error = Some(error),
        }
    }

    pub fn test_ai(&mut self, cx: &mut Context<Self>) {
        if self.ai_busy() {
            return;
        }
        self.ai_test = AiTest::Testing;
        self.last_error = None;
        run(
            cx,
            self.source.test_ai(),
            |model: &mut Self, result, _| match result {
                Ok(outcome) => model.ai_test = AiTest::Done(outcome),
                Err(error) => {
                    model.ai_test = AiTest::Idle;
                    model.last_error = Some(error);
                }
            },
        );
        cx.notify();
    }
}
