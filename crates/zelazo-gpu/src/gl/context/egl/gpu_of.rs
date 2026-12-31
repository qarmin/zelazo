use std::{ffi::CStr, path::PathBuf, sync::PoisonError};

use glow::HasContext;
use glutin::{
    api::egl::{device::Device, display::Display},
    display::{AsRawDisplay, GetDisplayExtensions, GlDisplay, RawDisplay},
};

use super::WARMED;
use crate::gl::DmaBufImporter;

/// What the context needs to import DMA-BUFs and where its GPU is, read while it is current.
#[derive(Clone, Default)]
pub(in crate::gl::context) struct GpuOf {
    pub(in crate::gl::context) importer: Option<DmaBufImporter>,
    pub(in crate::gl::context) render_node: Option<PathBuf>,
}

impl GpuOf {
    pub(in crate::gl::context) fn of(display: &Display, gl: &glow::Context) -> Self {
        // SAFETY: the context is current on this thread.
        let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
        let software = ["llvmpipe", "softpipe", "swrast"]
            .iter()
            .any(|name| renderer.contains(name));
        let render_node = display_render_node(display)
            .or_else(|| warmed_render_node(display))
            .or_else(|| (!software).then(only_render_node).flatten());
        let importer = match display.raw_display() {
            RawDisplay::Egl(raw) => {
                let extensions = display.extensions();
                // SAFETY: the display is initialized and kept by the context made of it, which the importer is used
                // with; the names resolve on it, and that context is current on this thread.
                unsafe {
                    DmaBufImporter::new(
                        raw,
                        &|name| extensions.contains(name),
                        &|name| display.get_proc_address(name),
                        gl,
                    )
                }
            }
            #[expect(unreachable_patterns, reason = "other platforms of glutin are not built")]
            _ => None,
        };
        Self { importer, render_node }
    }
}

/// The DRM render node of the device behind `display`. Not glutin's `Display::device`: it asserts on a display
/// without a device (Mesa on Xvfb), which panics a debug build (`EXTERNAL_DEPS.md` EN-13).
pub(in crate::gl::context) fn display_render_node(display: &Display) -> Option<PathBuf> {
    const EGL_EXTENSIONS: i32 = 0x3055;
    const EGL_DEVICE_EXT: i32 = 0x322C;
    const EGL_DRM_RENDER_NODE_FILE_EXT: i32 = 0x3377;
    let RawDisplay::Egl(raw) = display.raw_display();
    let egl = display.egl();
    // SAFETY: EGL_EXTENSIONS of no display gives the client extensions as a static string or null.
    let client = unsafe { egl.QueryString(std::ptr::null(), EGL_EXTENSIONS) };
    if client.is_null() {
        return None;
    }
    // SAFETY: not null, so a static NUL-terminated string.
    let client = unsafe { CStr::from_ptr(client) }.to_string_lossy();
    let has = |name: &str| client.split_ascii_whitespace().any(|extension| extension == name);
    if !(has("EGL_EXT_device_query") || has("EGL_EXT_device_base")) {
        return None;
    }
    let mut device: isize = 0;
    // SAFETY: the display is initialized, the extension that defines the function is there, and `device` is written.
    let queried = unsafe { egl.QueryDisplayAttribEXT(raw, EGL_DEVICE_EXT, &raw mut device) };
    if queried == 0 || device == 0 {
        return None;
    }
    // SAFETY: a device of this display; the string is static or null.
    let node = unsafe { egl.QueryDeviceStringEXT(device as *const _, EGL_DRM_RENDER_NODE_FILE_EXT) };
    if node.is_null() {
        return None;
    }
    // SAFETY: not null, so a NUL-terminated string that lives as long as the device.
    let node = unsafe { CStr::from_ptr(node) };
    Some(PathBuf::from(node.to_string_lossy().into_owned()))
}

/// The render node `warm_up` read from the same EGL display, before getting it again made Mesa forget its device
/// (`EXTERNAL_DEPS.md` EN-15).
fn warmed_render_node(display: &Display) -> Option<PathBuf> {
    let RawDisplay::Egl(raw) = display.raw_display();
    WARMED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|warm| matches!(warm.display.raw_display(), RawDisplay::Egl(warmed) if warmed == raw))
        .and_then(|warm| warm.render_node.clone())
}

/// The render node of the only GPU EGL lists, for a hardware context whose display names no device, as one that
/// another library got again (`EXTERNAL_DEPS.md` EN-15). With more than one GPU the node stays unknown.
fn only_render_node() -> Option<PathBuf> {
    let mut nodes = Device::query_devices()
        .ok()?
        .filter_map(|device| device.drm_render_device_node_path());
    let node = nodes.next()?;
    nodes.next().is_none().then(|| node.to_path_buf())
}
