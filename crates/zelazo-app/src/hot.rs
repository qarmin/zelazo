//! Level 1 hot reload: with the `hotpatch` feature the application's `view`, `window_view` and `update` are called
//! through subsecond's jump table by their own function items (as Dioxus calls components), so a patch that
//! `dx serve --hotpatch` sends runs their new code; without the feature they are plain calls.

use zelazo_ir::WindowId;

use crate::{App, Element, Task, ViewCx};

#[cfg(feature = "hotpatch")]
pub(crate) fn view<A: App>(app: &A, cx: &ViewCx) -> Element<A::Msg> {
    subsecond::HotFn::current(<A as App>::view).call((app, cx))
}

#[cfg(not(feature = "hotpatch"))]
pub(crate) fn view<A: App>(app: &A, cx: &ViewCx) -> Element<A::Msg> {
    app.view(cx)
}

#[cfg(feature = "hotpatch")]
pub(crate) fn window_view<A: App>(app: &A, id: WindowId, cx: &ViewCx) -> Element<A::Msg> {
    subsecond::HotFn::current(<A as App>::window_view).call((app, id, cx))
}

#[cfg(not(feature = "hotpatch"))]
pub(crate) fn window_view<A: App>(app: &A, id: WindowId, cx: &ViewCx) -> Element<A::Msg> {
    app.window_view(id, cx)
}

#[cfg(feature = "hotpatch")]
pub(crate) fn update<A: App>(app: &mut A, msg: A::Msg) -> Task<A::Msg> {
    subsecond::HotFn::current(<A as App>::update).call((app, msg))
}

#[cfg(not(feature = "hotpatch"))]
pub(crate) fn update<A: App>(app: &mut A, msg: A::Msg) -> Task<A::Msg> {
    app.update(msg)
}
