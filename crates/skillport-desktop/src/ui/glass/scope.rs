//! A source bracket delegates GPUI layout exactly. Protected children keep
//! their space but cannot produce hitboxes, deferred draws, or paint commands
//! when obscured. No pixel inspection or redaction after capture.

use std::cell::Cell;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window, WindowId,
};

use crate::ui::OverlayLayer;

thread_local! {
    static BACKGROUND: Cell<Option<WindowId>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Workspace,
    Parent,
    Sensitive,
}

struct Scope {
    role: Role,
    child: AnyElement,
}

/// Exclude sensitive content from a modal background before GPUI paints it.
/// The owning model is still responsible for revoking the underlying data.
pub fn sensitive_content(child: impl IntoElement) -> AnyElement {
    Scope {
        role: Role::Sensitive,
        child: child.into_any_element(),
    }
    .into_any_element()
}

pub(crate) fn workspace(
    child: impl IntoElement,
    revision: u64,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let child = child.into_any_element();
    if let Some(layer) = OverlayLayer::of(window, cx) {
        layer.read(cx).glass.workspace.set(revision);
    }
    Scope {
        role: Role::Workspace,
        child,
    }
    .into_any_element()
}

pub(crate) fn parent(child: AnyElement) -> AnyElement {
    Scope {
        role: Role::Parent,
        child,
    }
    .into_any_element()
}

impl Element for Scope {
    type RequestLayoutState = ();
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let id = Some(window.window_handle().window_id());
        if self.role == Role::Sensitive && BACKGROUND.get() == id {
            if let Some(layer) = OverlayLayer::of(window, cx) {
                layer.read(cx).glass.exclude();
            }
            return false;
        }
        let source = self.role != Role::Sensitive
            && OverlayLayer::of(window, cx).is_some_and(|layer| layer.read(cx).glass.active);
        let prior = BACKGROUND.replace(if source { id } else { BACKGROUND.get() });
        self.child.prepaint(window, cx);
        BACKGROUND.set(prior);
        true
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        visible: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !*visible {
            return;
        }
        // Once the current-generation blurred backdrop image is ready, skip
        // painting the live workspace/parent underneath so translucent Mica
        // regions never reveal sharp duplicate text.
        if self.role != Role::Sensitive
            && OverlayLayer::of(window, cx).is_some_and(|layer| layer.read(cx).glass.is_ready())
        {
            return;
        }
        #[cfg(windows)]
        let source = (self.role != Role::Sensitive)
            .then(|| crate::platform::scene::source(window))
            .flatten();
        #[cfg(windows)]
        if let Some(source) = &source {
            source.boundary(window, true, self.role == Role::Workspace);
        }
        self.child.paint(window, cx);
        #[cfg(windows)]
        if let Some(source) = &source {
            source.boundary(window, false, self.role == Role::Workspace);
        }
    }
}
