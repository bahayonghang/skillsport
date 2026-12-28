//! A single, scoped hand-off from GPUI's ordinary Windows presentation path.
//! No window capture API, frame history, or secondary window. Overlapping
//! primitives retain paint order in Scene::batches. Full-workspace quads mark
//! the exact ranges occupied by the page and each parent, not the plugins,
//! title bar, deferred popovers, scrim, previous image or foreground.

mod atlas;
mod platform;
mod probe;
mod raster;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

use futures_channel::oneshot;
use gpui::{Bounds, Hsla, ImageId, Pixels, PlatformTextSystem, Scene, Window, WindowId};

use self::atlas::Atlas;
pub(crate) use self::platform::application;
use self::raster::Frame;
use crate::ui::{GlassFailure, GlassStats};

thread_local! {
    static SOURCES: RefCell<HashMap<WindowId, Weak<Source>>> = RefCell::default();
}

pub(crate) fn source(window: &Window) -> Option<Rc<Source>> {
    SOURCES.with_borrow(|sources| sources.get(&window.window_handle().window_id())?.upgrade())
}

type Answer = std::result::Result<Frame, GlassFailure>;

struct Request {
    generation: u32,
    expected: usize,
    bounds: Bounds<Pixels>,
    scale: f32,
    answer: oneshot::Sender<Answer>,
}

pub(crate) struct Source {
    id: WindowId,
    atlas: Arc<Atlas>,
    text: Arc<dyn PlatformTextSystem>,
    request: RefCell<Option<Request>>,
    bracket: Cell<usize>,
    starts: Cell<u64>,
    stats: RefCell<Weak<Cell<GlassStats>>>,
    probe: RefCell<Option<probe::Probe>>,
    submission: Cell<Option<(Instant, bool)>>,
}

impl Drop for Source {
    fn drop(&mut self) {
        self.revoke();
        SOURCES.with_borrow_mut(|sources| sources.remove(&self.id));
    }
}

impl Source {
    fn new(id: WindowId, atlas: Arc<Atlas>, text: Arc<dyn PlatformTextSystem>) -> Self {
        Self {
            id,
            atlas,
            text,
            request: RefCell::default(),
            bracket: Cell::default(),
            starts: Cell::default(),
            stats: RefCell::default(),
            probe: RefCell::default(),
            submission: Cell::default(),
        }
    }

    pub(crate) fn attach(&self, window: &Window, stats: &Rc<Cell<GlassStats>>) {
        self.stats.replace(Rc::downgrade(stats));
        self.probe.replace(probe::Probe::new(window));
        self.publish();
    }

    pub(crate) fn publish(&self) {
        let probe = self.probe.borrow();
        let Some(probe) = probe.as_ref() else { return };
        if let Some(stats) = self.stats.borrow().upgrade() {
            let (captures, active_sessions, textures) = self.counts();
            probe.publish(GlassStats {
                captures,
                active_sessions,
                textures,
                ..stats.get()
            });
        }
    }

    pub(crate) fn device_epoch(&self) -> u64 {
        self.atlas.device_epoch.get()
    }

    pub(crate) fn counts(&self) -> (u64, usize, usize) {
        (
            self.starts.get(),
            usize::from(self.request.borrow().is_some()),
            self.atlas.textures.borrow().len(),
        )
    }

    pub(crate) fn submitted(&self, start: Instant, image: Option<ImageId>) {
        if let Some(id) = image {
            self.atlas.textures.borrow_mut().insert(id);
        }
        self.submission.set(Some((start, image.is_some())));
    }

    fn finish_submission(&self) {
        let Some((start, ready)) = self.submission.take() else {
            return;
        };
        if let Some(stats) = self.stats.borrow().upgrade() {
            stats.update(|mut s| {
                let elapsed = start.elapsed();
                s.foreground.get_or_insert(elapsed);
                if ready && s.failure.is_none() && s.ready.is_none() {
                    s.ready = Some(elapsed);
                    s.rebuilds += 1;
                }
                s
            });
        }
    }

    pub(crate) fn request(
        &self,
        generation: u32,
        expected: usize,
        bounds: Bounds<Pixels>,
        scale: f32,
    ) -> oneshot::Receiver<Answer> {
        let (answer, receive) = oneshot::channel();
        self.request.replace(Some(Request {
            generation,
            expected,
            bounds,
            scale,
            answer,
        }));
        self.bracket.set(0);
        receive
    }

    pub(crate) fn revoke(&self) {
        self.submission.take();
        self.request.take();
        self.atlas.clear_frame();
        self.atlas.release_backgrounds();
    }

    pub(crate) fn boundary(&self, window: &mut Window, begin: bool, workspace: bool) {
        let request = self.request.borrow();
        let Some(request) = request.as_ref() else {
            return;
        };
        if workspace && begin {
            self.bracket.set(0);
            self.atlas.clear_frame();
        }
        let index = self.bracket.get();
        self.bracket.set(index + 1);
        self.atlas.collecting.set(begin);
        // The fill is below half a quantization step even on HDR. The tag
        // occupies the unused border field of a zero-border rectangle.
        let tag = marker(request.generation, index);
        window.paint_quad(gpui::fill(request.bounds, tag.opacity(f32::EPSILON)).border_color(tag));
    }

    fn presented(&self, scene: &Scene, visible: bool, scale: f32) {
        let Some(request) = self.request.take() else {
            return;
        };
        let result = if !visible {
            Err(GlassFailure::Hidden)
        } else if scale != request.scale || self.bracket.get() != 2 * request.expected {
            Err(GlassFailure::UncleanSource)
        } else {
            Frame::from_scene(scene, &request, &self.atlas, self.text.clone())
        };
        self.atlas.clear_frame();
        if result.is_ok() {
            self.starts.set(self.starts.get() + 1);
            if let Some(stats) = self.stats.borrow().upgrade() {
                stats.update(|s| GlassStats {
                    captures: self.starts.get(),
                    captured_at: Some(self.starts.get() + s.exclusions),
                    ..s
                });
            }
        }
        let _ = request.answer.send(result);
    }
}

type EdgeTag = Hsla;

fn marker(generation: u32, index: usize) -> EdgeTag {
    EdgeTag {
        h: (generation >> 16) as f32 / 65536.,
        s: (generation & 65535) as f32 / 65536.,
        l: (index + 1) as f32 / 1024.,
        a: 1.,
    }
}
