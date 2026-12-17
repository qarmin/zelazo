use winit::event_loop::ActiveEventLoop;

/// Which windowing system winit connected to.
pub(super) fn windowing(event_loop: &ActiveEventLoop) -> &'static str {
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android"), feature = "wayland"))]
    {
        use winit::platform::wayland::ActiveEventLoopExtWayland as _;
        if event_loop.is_wayland() { "Wayland" } else { "X11" }
    }
    #[cfg(not(all(unix, not(target_os = "macos"), not(target_os = "android"), feature = "wayland")))]
    {
        let _ = event_loop;
        std::env::consts::OS
    }
}
