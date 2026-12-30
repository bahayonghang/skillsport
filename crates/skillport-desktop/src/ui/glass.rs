//! One frozen background per overlay stack. Reading the counters never asks
//! GPUI for another frame and never exposes scene contents or business ids.

mod scope;
pub use scope::sensitive_content;
pub(crate) use scope::{parent, workspace};

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, IntoElement as _, Pixels, RenderImage, Size, Styled as _,
    Window,
};

use super::OverlayLayer;
use crate::theme::{self, tokens::size, typography, Appearance};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum GlassFailure {
    Solid = 1,
    Unsupported,
    Hidden,
    InvalidSize,
    UncleanSource,
    MissingAsset,
    TimedOut,
    BlackFrame,
    DeviceLost,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlassStats {
    pub generation: u32,
    pub excluded_at: Option<u64>,
    pub captured_at: Option<u64>,
    pub captures: u64,
    pub active_sessions: usize,
    pub in_flight: usize,
    pub rebuilds: u64,
    pub textures: usize,
    pub foreground: Option<Duration>,
    pub ready: Option<Duration>,
    pub failure: Option<GlassFailure>,
    pub exclusions: u64,
}

#[derive(PartialEq)]
struct Identity {
    workspace: u64,
    viewport: Size<Pixels>,
    scale: f32,
    appearance: Appearance,
    font: typography::FontPreference,
    visible: bool,
    device: u64,
}

#[derive(Default)]
pub(super) struct Glass {
    pub(super) active: bool,
    workspace: Cell<u64>,
    key: Option<Identity>,
    generation: u32,
    requested: Option<Instant>,
    started: bool,
    image: Option<Arc<RenderImage>>,
    pending: bool,
    pub(super) stats: Rc<Cell<GlassStats>>,
}

impl Glass {
    pub(super) fn is_ready(&self) -> bool {
        self.active && self.image.is_some() && self.stats.get().failure.is_none()
    }

    pub(super) fn stats(&self, window: &Window) -> GlassStats {
        #[cfg(windows)]
        if let Some(source) = crate::platform::scene::source(window) {
            let (captures, active_sessions, textures) = source.counts();
            return GlassStats {
                captures,
                active_sessions,
                textures,
                ..self.stats.get()
            };
        }
        #[cfg(not(windows))]
        let _ = window;
        self.stats.get()
    }

    fn exclude(&self) {
        if self.pending {
            self.stats.update(|mut s| {
                if s.captured_at.is_none() {
                    s.exclusions += 1;
                    s.excluded_at = Some(s.exclusions + s.captures);
                }
                s
            });
        }
    }

    pub(super) fn invalidate(&mut self, window: &mut Window) {
        self.generation = self.generation.wrapping_add(1);
        self.key = None;
        self.started = false;
        self.stats.update(|s| GlassStats {
            generation: self.generation,
            ready: None,
            failure: None,
            excluded_at: None,
            captured_at: None,
            ..s
        });
        if let Some(image) = self.image.take() {
            if window.drop_image(image).is_err() {
                self.stats.update(|s| GlassStats {
                    failure: Some(GlassFailure::DeviceLost),
                    ..s
                });
            }
        }
        #[cfg(windows)]
        if let Some(source) = crate::platform::scene::source(window) {
            source.revoke();
        }
    }

    pub(super) fn visibility_changed(&mut self, window: &mut Window) {
        self.invalidate(window);
        self.requested = Some(Instant::now());
        if !window.is_visible() {
            self.stats.update(|s| GlassStats {
                failure: Some(GlassFailure::Hidden),
                ..s
            });
        }
        #[cfg(windows)]
        if let Some(source) = crate::platform::scene::source(window) {
            source.publish();
        }
    }

    pub(super) fn changed(&mut self, active: bool, window: &mut Window) {
        self.invalidate(window);
        self.active = active;
        self.requested = active.then(Instant::now);
        self.stats.update(|s| GlassStats {
            foreground: None,
            ..s
        });
    }

    fn identity(&self, window: &Window, cx: &App) -> Identity {
        Identity {
            workspace: self.workspace.get(),
            viewport: window.viewport_size(),
            scale: window.scale_factor(),
            appearance: *cx.global::<Appearance>(),
            font: typography::font_preference(),
            visible: window.is_visible(),
            #[cfg(windows)]
            device: crate::platform::scene::source(window).map_or(0, |s| s.device_epoch()),
            #[cfg(not(windows))]
            device: 0,
        }
    }

    pub(super) fn render(
        &mut self,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<OverlayLayer>,
    ) -> Option<AnyElement> {
        if !self.active {
            return None;
        }
        let key = self.identity(window, cx);
        let viewport = key.viewport;
        let bounds = Bounds::new(
            gpui::point(Pixels::ZERO, size::TITLE_BAR),
            gpui::size(viewport.width, viewport.height - size::TITLE_BAR),
        );
        if self.key.as_ref() != Some(&key) {
            if self.key.is_some() {
                self.invalidate(window);
                self.requested = Some(Instant::now());
            }
            let failure = if !key.visible {
                Some(GlassFailure::Hidden)
            } else if !key.appearance.backdrop.root_is_transparent() {
                Some(GlassFailure::Solid)
            } else if bounds.is_empty() {
                Some(GlassFailure::InvalidSize)
            } else {
                None
            };
            self.stats.update(|s| GlassStats { failure, ..s });
            self.key = Some(key);
        }
        if !self.pending && !self.started && self.stats.get().failure.is_none() {
            #[cfg(windows)]
            self.schedule(depth, bounds, window, cx);
            #[cfg(not(windows))]
            {
                let _ = depth;
                self.stats.update(|s| GlassStats {
                    failure: Some(GlassFailure::Unsupported),
                    ..s
                });
            }
        }
        let stats = self.stats.clone();
        let image = self.image.clone();
        let requested = self.requested?;
        Some(
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let uploaded = image.and_then(|image| {
                        let id = image.id;
                        if window
                            .paint_image(bounds, bounds, Default::default(), image, 0, false)
                            .is_ok()
                        {
                            Some(id)
                        } else {
                            stats.update(|s| GlassStats {
                                ready: None,
                                failure: Some(GlassFailure::DeviceLost),
                                ..s
                            });
                            None
                        }
                    });
                    #[cfg(windows)]
                    if let Some(source) = crate::platform::scene::source(window) {
                        source.submitted(requested, uploaded);
                        return;
                    }
                    debug_assert!(uploaded.is_none());
                    stats.update(|mut s| {
                        s.foreground.get_or_insert_with(|| requested.elapsed());
                        s
                    });
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }

    #[cfg(windows)]
    fn schedule(
        &mut self,
        depth: usize,
        bounds: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<OverlayLayer>,
    ) {
        use futures_util::future::{select, Either};

        let Some(source) = crate::platform::scene::source(window) else {
            self.stats.update(|s| GlassStats {
                failure: Some(GlassFailure::Unsupported),
                ..s
            });
            return;
        };
        self.pending = true;
        self.started = true;
        let generation = self.generation;
        let receive = source.request(generation, depth, bounds, window.scale_factor());
        let base = theme::tokens(cx).window_bg;
        let executor = cx.background_executor().clone();
        let timeout = Duration::from_secs(2);
        let deadline = Instant::now() + timeout;
        let stats = self.stats.clone();
        stats.update(|s| GlassStats { in_flight: 1, ..s });
        source.publish();
        // The window owns the sender. A waiting receiver must not keep it alive.
        let source = Rc::downgrade(&source);
        cx.spawn_in(window, async move |this, cx| {
            let result = match select(receive, executor.timer(timeout)).await {
                Either::Left((Ok(Ok(frame)), _)) => {
                    executor
                        .spawn(async move { frame.render(base, deadline) })
                        .await
                }
                Either::Left((Ok(Err(reason)), _)) => Err(reason),
                Either::Left((Err(_), _)) => Err(GlassFailure::UncleanSource),
                Either::Right(_) => Err(GlassFailure::TimedOut),
            };
            stats.update(|s| GlassStats { in_flight: 0, ..s });
            let Some(source) = source.upgrade() else {
                return;
            };
            let _ = cx.update(|window, cx| {
                let _ = this.update(cx, |layer, cx| {
                    let glass = &mut layer.glass;
                    glass.pending = false;
                    if glass.generation == generation
                        && glass.key.as_ref() == Some(&glass.identity(window, cx))
                    {
                        match result {
                            Ok(image) => glass.image = Some(image),
                            Err(reason) => {
                                source.revoke();
                                glass.stats.update(|s| GlassStats {
                                    failure: Some(reason),
                                    ..s
                                });
                            }
                        }
                    }
                    source.publish();
                    if glass.active {
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }
}
