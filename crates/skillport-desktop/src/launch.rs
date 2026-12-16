//! Launch requests and core events -> the UI thread (spec D31, §4.4).
//!
//! Everything that reaches the shell from outside the GPUI event loop goes
//! through one channel of [`ShellMessage`]s:
//! - argv forwarded by a second launch (single-instance listener thread),
//! - URLs from the platform (macOS `on_open_urls`),
//! - [`CoreEvent`]s from core services (the desktop [`EventSink`]).
//!
//! A foreground task in `app.rs` drains the channel and calls [`dispatch`].
//! Deep links are not handed to the model directly: they go through the same
//! core queue as 1.x (`services::deep_link`), which holds cold-start intents
//! until the window is ready ([`LaunchRouter::mark_ready`]) and then emits
//! `CoreEvent::ImportIntent`, which [`dispatch`] gives to
//! [`ImportIntentModel`].

use std::sync::Arc;

use gpui::{App, Entity};
use skillport_core::events::{CoreEvent, EventDeliveryError, EventSink};
use skillport_core::services::deep_link::{
    mark_import_intent_ready, submit_import_intent, ImportIntentState,
};

use crate::models::import_intent::ImportIntentModel;
use crate::models::projects::ProjectsModel;
use crate::models::startup::StartupModel;
use crate::platform::launch_args::{classify_args, classify_urls, LaunchRequest};

/// One message for the UI thread.
#[derive(Debug, Clone)]
pub enum ShellMessage {
    /// The argv of a second launch, forwarded by the single-instance listener.
    Forwarded(Vec<String>),
    /// URLs the platform asked the running app to open (macOS).
    OpenUrls(Vec<String>),
    Core(CoreEvent),
}

pub type ShellSender = async_channel::Sender<ShellMessage>;
pub type ShellReceiver = async_channel::Receiver<ShellMessage>;

pub fn shell_channel() -> (ShellSender, ShellReceiver) {
    async_channel::unbounded()
}

/// Route platform "open these URLs" callbacks (macOS `on_open_urls`) into the
/// shell channel. Windows and Linux deliver links through argv instead, so
/// this is a no-op there.
pub trait ForwardOpenUrls: Sized {
    fn forward_open_urls(self, sender: ShellSender) -> Self;
}

impl ForwardOpenUrls for gpui::Application {
    fn forward_open_urls(self, sender: ShellSender) -> Self {
        #[cfg(target_os = "macos")]
        self.on_open_urls(move |urls| {
            let _ = sender.try_send(ShellMessage::OpenUrls(urls));
        });
        #[cfg(not(target_os = "macos"))]
        drop(sender);
        self
    }
}

/// The desktop [`EventSink`]: a non-blocking send into the shell channel.
/// `try_emit` fails once the UI side is gone.
#[derive(Clone)]
pub struct ChannelEventSink(ShellSender);

impl EventSink for ChannelEventSink {
    fn emit(&self, event: CoreEvent) {
        let _ = self.0.try_send(ShellMessage::Core(event));
    }

    fn try_emit(&self, event: CoreEvent) -> Result<(), EventDeliveryError> {
        self.0
            .try_send(ShellMessage::Core(event))
            .map_err(|_| EventDeliveryError)
    }
}

/// Owns the core import-intent queue for this process.
pub struct LaunchRouter {
    sink: ChannelEventSink,
    intents: ImportIntentState,
}

impl LaunchRouter {
    pub fn new(sender: ShellSender) -> Self {
        Self {
            sink: ChannelEventSink(sender),
            intents: ImportIntentState::default(),
        }
    }

    pub fn sender(&self) -> ShellSender {
        self.sink.0.clone()
    }

    /// The desktop [`EventSink`] for operations that emit core events.
    pub fn event_sink(&self) -> Arc<dyn EventSink> {
        Arc::new(self.sink.clone())
    }

    /// Classify and submit an argv (cold start or forwarded). Returns `false`
    /// when a deep link was present but rejected or not delivered.
    pub fn submit_args(&self, argv: &[String]) -> bool {
        self.submit(classify_args(argv), argv.len())
    }

    /// Submit platform URLs one by one.
    pub fn submit_urls(&self, urls: &[String]) -> bool {
        let mut all_accepted = true;
        for request in classify_urls(urls) {
            all_accepted &= self.submit(request, 1);
        }
        all_accepted
    }

    /// The window can show the import flow: flush queued cold-start intents
    /// once (later calls do nothing).
    pub fn mark_ready(&self) {
        if let Err(error) = mark_import_intent_ready(&self.sink, &self.intents) {
            tracing::warn!(code = error.code(), "Could not flush queued import intents");
        }
    }

    fn submit(&self, request: LaunchRequest, argument_count: usize) -> bool {
        let LaunchRequest::Import(parsed) = request else {
            return true;
        };
        match parsed.and_then(|intent| submit_import_intent(&self.sink, &self.intents, intent)) {
            Ok(()) => true,
            Err(error) => {
                // Never log the URI, source or argv (1.x contract).
                tracing::warn!(
                    code = error.code(),
                    argument_count,
                    "Rejected an import intent"
                );
                false
            }
        }
    }
}

/// The models core events are delivered to.
pub struct ShellConsumers {
    pub usage: Option<Entity<crate::models::usage::UsageModel>>,
    pub skills_cli: Option<Entity<crate::models::skills_cli::SkillsCliModel>>,
    pub central: Option<Entity<crate::models::central::CentralModel>>,
    pub import_intents: Entity<ImportIntentModel>,
    /// `CoreEvent::ProjectScanned` (spec §4.4); `None` before the shell
    /// models exist.
    pub projects: Option<Entity<ProjectsModel>>,
    /// `CoreEvent::MigrationProgress` from the legacy Central migration.
    pub startup: Option<Entity<StartupModel>>,
}

/// What the pump should do after [`dispatch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispatched {
    /// Raise the main window (a second launch or a platform URL arrived).
    Activate,
    Handled,
}

/// Handle one message on the UI thread. A forwarded deep link is submitted to
/// the core queue here and reaches the model as the `ImportIntent` message
/// that follows, so the caller raises the window (on [`Dispatched::Activate`])
/// before the import flow changes, like 1.x.
pub fn dispatch(
    message: ShellMessage,
    router: &LaunchRouter,
    consumers: &ShellConsumers,
    cx: &mut App,
) -> Dispatched {
    match message {
        ShellMessage::Forwarded(argv) => {
            router.submit_args(&argv);
            Dispatched::Activate
        }
        ShellMessage::OpenUrls(urls) => {
            router.submit_urls(&urls);
            Dispatched::Activate
        }
        ShellMessage::Core(CoreEvent::ImportIntent(intent)) => {
            consumers
                .import_intents
                .update(cx, |model, cx| model.deliver(&intent, cx));
            Dispatched::Handled
        }
        ShellMessage::Core(CoreEvent::ProjectScanned(payload)) => {
            if let Some(projects) = &consumers.projects {
                projects.update(cx, |model, cx| model.on_scanned(&payload, cx));
            }
            Dispatched::Handled
        }
        ShellMessage::Core(CoreEvent::MigrationProgress(progress)) => {
            if let Some(startup) = &consumers.startup {
                startup.update(cx, |model, cx| model.on_migration(&progress, cx));
            }
            Dispatched::Handled
        }
        ShellMessage::Core(
            event @ (CoreEvent::AiTagProgress(_)
            | CoreEvent::CentralClearProgress(_)
            | CoreEvent::SkillUpdateProgress(_)
            | CoreEvent::UpdateCenterJobProgress(_)
            | CoreEvent::UpdateInventoryProgress(_)
            | CoreEvent::PortableBundleProgress(_)),
        ) => {
            if let Some(central) = &consumers.central {
                central.update(cx, |model, cx| model.on_progress(&event, cx));
            }
            Dispatched::Handled
        }
        ShellMessage::Core(CoreEvent::SkillsCliUpdateProgress(progress)) => {
            if let Some(model) = &consumers.skills_cli {
                model.update(cx, |m, cx| m.on_progress(&progress, cx));
            }
            Dispatched::Handled
        }
        ShellMessage::Core(CoreEvent::UsageTargetChanged { target_id }) => {
            if let Some(model) = &consumers.usage {
                model.update(cx, |m, cx| m.target_changed(&target_id, cx));
            }
            Dispatched::Handled
        }
        ShellMessage::Core(CoreEvent::UsageScanCompleted { target_id }) => {
            if let Some(model) = &consumers.usage {
                model.update(cx, |m, cx| m.scan_completed(&target_id, cx));
            }
            Dispatched::Handled
        }
        // Other consumers (spec §4.4) attach here with their tickets.
        ShellMessage::Core(_) => Dispatched::Handled,
    }
}

#[cfg(test)]
mod tests;
