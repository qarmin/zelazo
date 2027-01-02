//! The methods of [`Harness`] that hand messages to the test or take them, and the builders, which must return the
//! typed harness: everything else is [`HarnessCore`]'s, reached through `Deref`.

use std::marker::PhantomData;

use zelazo_app::{AnyMsg, App, Key, Modifiers, PointerButton, Runtime};
use zelazo_ir::{Code, Severity};
use zelazo_scene::Assets;
use zelazo_theme::{Theme, ThemeChoice};
use zelazo_video::Videos;

use crate::{
    cause::Reason,
    error::HarnessError,
    harness::{Harness, HarnessCore},
    input::KeyOutcome,
    selector::Selector,
};

fn typed<A: App>(msg: AnyMsg) -> Result<A::Msg, HarnessError> {
    msg.downcast::<A::Msg>()
        .map(|msg| *msg)
        .map_err(|_| HarnessError::ForeignMessage(std::any::type_name::<A::Msg>()))
}

fn typed_option<A: App>(msg: Result<Option<AnyMsg>, HarnessError>) -> Result<Option<A::Msg>, HarnessError> {
    msg?.map(typed::<A>).transpose()
}

fn typed_outcome<A: App>(
    outcome: Result<KeyOutcome<AnyMsg>, HarnessError>,
) -> Result<KeyOutcome<A::Msg>, HarnessError> {
    Ok(match outcome? {
        KeyOutcome::Message(msg) => KeyOutcome::Message(typed::<A>(msg)?),
        KeyOutcome::Ignored => KeyOutcome::Ignored,
        KeyOutcome::FocusMoved(key) => KeyOutcome::FocusMoved(key),
        KeyOutcome::Scrolled(key) => KeyOutcome::Scrolled(key),
        KeyOutcome::Edited => KeyOutcome::Edited,
        KeyOutcome::CaretMoved => KeyOutcome::CaretMoved,
        KeyOutcome::Copied => KeyOutcome::Copied,
    })
}

impl<A: App> Harness<A> {
    pub fn new(app: A) -> Self {
        Self::with_runtime(Runtime::with_inline_executor(app))
    }

    pub fn with_runtime(mut runtime: Runtime<A>) -> Self {
        runtime.check_views(true);
        Self {
            core: HarnessCore::with_driven(Box::new(runtime)),
            typed: PhantomData,
        }
    }

    /// The same harness after `change`, for the builder methods of [`HarnessCore`].
    pub(crate) fn map(self, change: impl FnOnce(HarnessCore) -> HarnessCore) -> Self {
        Self {
            core: change(self.core),
            typed: PhantomData,
        }
    }

    pub fn app(&self) -> &A {
        self.runtime().app()
    }

    pub fn runtime(&self) -> &Runtime<A> {
        self.core
            .runtime
            .as_any()
            .downcast_ref()
            .expect("the harness drives a Runtime<A>")
    }

    /// The runtime to change; the frame is built again, as anything may have changed.
    pub fn runtime_mut(&mut self) -> &mut Runtime<A> {
        self.core.dirty.add(Reason::View);
        self.runtime_unmarked()
    }

    /// The window title an update asked for since the last call (see [`Runtime::take_title`]). Unlike taking it
    /// through `runtime_mut`, this leaves the frame clean: a window asks every frame, and marking it stale each time
    /// built frames without end in an idle window.
    pub fn take_title(&mut self) -> Option<String> {
        self.runtime_unmarked().take_title()
    }

    /// Whether an update asked to close the application (see [`Runtime::take_quit`]); leaves the frame clean like
    /// [`Harness::take_title`].
    pub fn take_quit(&mut self) -> bool {
        self.runtime_unmarked().take_quit()
    }

    /// The zoom an update asked for since the last call (see [`Runtime::take_zoom`]); leaves the frame clean like
    /// [`Harness::take_title`].
    pub fn take_zoom(&mut self) -> Option<f32> {
        self.runtime_unmarked().take_zoom()
    }

    /// What updates asked of the window manager since the last call (see [`Runtime::take_window_requests`]); leaves
    /// the frame clean like [`Harness::take_title`].
    pub fn take_window_requests(&mut self) -> Vec<zelazo_app::WindowRequest> {
        self.runtime_unmarked().take_window_requests()
    }

    /// Tells the application where its window is (see [`Runtime::set_window_placement`]); leaves the frame clean like
    /// [`Harness::take_title`].
    pub fn set_window_placement(&mut self, placement: zelazo_app::WindowPlacement) {
        self.runtime_unmarked().set_window_placement(placement);
    }

    /// What the application shows in the tray now (see [`App::tray`]); a test reads its menu here.
    pub fn tray(&mut self) -> Option<zelazo_app::TraySpec> {
        self.runtime_unmarked().tray()
    }

    /// Presses the tray's icon or an item of its menu as the user does.
    pub fn press_tray(&mut self, press: &zelazo_app::TrayPress) -> Result<(), HarnessError> {
        Ok(self.runtime_mut().press_tray(press)?)
    }

    /// Tells the application that the system is short of memory (see [`App::memory_low`]), as Android and iOS do.
    pub fn memory_low(&mut self) {
        self.runtime_mut().memory_low();
    }

    fn runtime_unmarked(&mut self) -> &mut Runtime<A> {
        self.core
            .runtime
            .as_any_mut()
            .downcast_mut()
            .expect("the harness drives a Runtime<A>")
    }

    /// Messages sent to `inbox` from other threads are delivered with every pump of the tasks; a window wakes for
    /// them.
    #[must_use]
    pub fn listen(mut self, inbox: &zelazo_app::Inbox<A::Msg>) -> Self {
        self.runtime_mut().listen(inbox);
        self
    }

    #[must_use]
    pub fn size(self, width: u32, height: u32) -> Self {
        self.map(|core| core.size(width, height))
    }

    /// The smallest window the application lets a user make (`WindowOptions::min_size`): `unfit` does not try smaller.
    #[must_use]
    pub fn least_window(self, width: u32, height: u32) -> Self {
        self.map(|mut core| {
            core.set_least_window(width, height);
            core
        })
    }

    #[must_use]
    pub fn scale(self, scale: f32) -> Self {
        self.map(|core| core.scale(scale))
    }

    #[must_use]
    pub fn still(self) -> Self {
        self.map(HarnessCore::still)
    }

    #[must_use]
    pub fn incremental(self) -> Self {
        self.map(HarnessCore::incremental)
    }

    #[must_use]
    pub fn assets(self, assets: impl Assets + 'static) -> Self {
        self.map(|core| core.assets(assets))
    }

    #[must_use]
    pub fn allow(self, code: Code) -> Self {
        self.map(|core| core.allow(code))
    }

    #[must_use]
    pub fn fail_from(self, minimum: Severity) -> Self {
        self.map(|core| core.fail_from(minimum))
    }

    #[must_use]
    pub fn theme(self, theme: Theme) -> Self {
        self.map(|core| core.theme(theme))
    }

    #[must_use]
    pub fn theme_choice(self, choice: ThemeChoice) -> Self {
        self.map(|core| core.theme_choice(choice))
    }

    #[must_use]
    pub fn font(self, data: Vec<u8>) -> Self {
        self.map(|core| core.font(data))
    }

    #[must_use]
    pub fn drag_scrolls(self, on: bool) -> Self {
        self.map(|core| core.drag_scrolls(on))
    }

    #[must_use]
    pub fn videos(self, videos: Videos) -> Self {
        self.map(|core| core.videos(videos))
    }

    /// See [`crate::HarnessCore::release`].
    pub fn release(&mut self, selector: impl Into<Selector>) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.release(selector))
    }

    /// See [`crate::HarnessCore::click`].
    pub fn click(&mut self, selector: impl Into<Selector>) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.click(selector))
    }

    /// See [`crate::HarnessCore::click_with`].
    pub fn click_with(
        &mut self,
        selector: impl Into<Selector>,
        modifiers: Modifiers,
    ) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.click_with(selector, modifiers))
    }

    /// See [`crate::HarnessCore::click_times`].
    pub fn click_times(&mut self, selector: impl Into<Selector>, clicks: u8) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.click_times(selector, clicks))
    }

    /// See [`crate::HarnessCore::double_click`].
    pub fn double_click(&mut self, selector: impl Into<Selector>) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.double_click(selector))
    }

    /// See [`crate::HarnessCore::rotate`].
    pub fn rotate(&mut self, selector: impl Into<Selector>, rotation: f32) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.rotate(selector, rotation))
    }

    /// See [`crate::HarnessCore::pinch_turn`].
    pub fn pinch_turn(
        &mut self,
        selector: impl Into<Selector>,
        scale: f32,
        rotation: f32,
    ) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.pinch_turn(selector, scale, rotation))
    }

    /// See [`crate::HarnessCore::pinch`].
    pub fn pinch(&mut self, selector: impl Into<Selector>, scale: f32) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.pinch(selector, scale))
    }

    /// See [`crate::HarnessCore::set_modifiers`].
    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.core.set_modifiers(modifiers);
    }

    /// See [`crate::HarnessCore::drag_to`].
    pub fn drag_to(&mut self, x: f32, y: f32) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.drag_to(x, y))
    }

    /// See [`crate::HarnessCore::middle_click`].
    pub fn middle_click(&mut self, selector: impl Into<Selector>) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.middle_click(selector))
    }

    /// See [`crate::HarnessCore::button_down`].
    pub fn button_down(
        &mut self,
        selector: impl Into<Selector>,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.button_down(selector, button, modifiers))
    }

    /// See [`crate::HarnessCore::button_up`].
    pub fn button_up(
        &mut self,
        selector: impl Into<Selector>,
        button: PointerButton,
    ) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.button_up(selector, button))
    }

    /// See [`crate::HarnessCore::nav_click`].
    pub fn nav_click(
        &mut self,
        selector: impl Into<Selector>,
        button: PointerButton,
    ) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.nav_click(selector, button))
    }

    /// See [`crate::HarnessCore::context_click`].
    pub fn context_click(&mut self, selector: impl Into<Selector>) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.context_click(selector))
    }

    /// See [`crate::HarnessCore::release_key`].
    pub fn release_key(&mut self, key: Key, modifiers: Modifiers) -> Result<Option<A::Msg>, HarnessError> {
        typed_option::<A>(self.core.release_key(key, modifiers))
    }

    /// See [`crate::HarnessCore::press_key`].
    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) -> Result<KeyOutcome<A::Msg>, HarnessError> {
        typed_outcome::<A>(self.core.press_key(key, modifiers))
    }

    /// See [`crate::HarnessCore::key`].
    pub fn key(&mut self, key: Key) -> Result<KeyOutcome<A::Msg>, HarnessError> {
        typed_outcome::<A>(self.core.key(key))
    }

    /// Delivers a message to the application as if a task had produced it.
    pub fn send(&mut self, msg: A::Msg) {
        self.core.send(Box::new(msg));
    }
}
