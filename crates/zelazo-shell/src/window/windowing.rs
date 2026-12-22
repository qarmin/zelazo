use winit::event_loop::ActiveEventLoop;

/// Which windowing system winit connected to.
pub(super) fn windowing(event_loop: &ActiveEventLoop) -> &'static str {
    let name = windowing_name(event_loop);
    let x11 = name == X11
        || (cfg!(all(
            unix,
            not(target_os = "macos"),
            not(target_os = "android"),
            feature = "x11"
        )) && !cfg!(feature = "wayland"));
    crate::platform::WINDOW_ON_X11.store(x11, std::sync::atomic::Ordering::Relaxed);
    name
}

const X11: &str = "X11";

fn windowing_name(event_loop: &ActiveEventLoop) -> &'static str {
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android"), feature = "wayland"))]
    {
        use winit::platform::wayland::ActiveEventLoopExtWayland as _;
        if event_loop.is_wayland() { "Wayland" } else { X11 }
    }
    #[cfg(not(all(unix, not(target_os = "macos"), not(target_os = "android"), feature = "wayland")))]
    {
        let _ = event_loop;
        std::env::consts::OS
    }
}
