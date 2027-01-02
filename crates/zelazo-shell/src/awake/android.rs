use winit::{
    event_loop::ActiveEventLoop,
    platform::android::{
        ActiveEventLoopExtAndroid,
        activity::{AndroidApp, WindowManagerFlags},
    },
};

use super::{Held, Hold};

/// `FLAG_KEEP_SCREEN_ON` of the activity's window.
struct Flag(AndroidApp);

impl Hold for Flag {}

impl Drop for Flag {
    fn drop(&mut self) {
        self.0
            .set_window_flags(WindowManagerFlags::empty(), WindowManagerFlags::KEEP_SCREEN_ON);
    }
}

pub(super) fn hold(event_loop: &ActiveEventLoop) -> Held {
    let app = event_loop.android_app().clone();
    app.set_window_flags(WindowManagerFlags::KEEP_SCREEN_ON, WindowManagerFlags::empty());
    Box::new(Flag(app))
}
