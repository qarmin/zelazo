//! Whether the GPU was reset under a context: after that the context draws garbage or nothing and has to be made again.
//! glow has no such call, so the function is loaded here.

use std::ffi::CStr;

use glow::HasContext;
use glutin::{
    context::{ContextApi, ContextAttributesBuilder, Robustness},
    display::GlDisplay,
};
use raw_window_handle::RawWindowHandle;

use super::{
    platform::{self, Config, Display, NotCurrentContext},
    text,
};
use crate::{error::GpuError, gl::GlLevel};

/// `ZELAZO_GL_ROBUST=0`: a plain context, which costs a driver no bounds checks but never tells of a reset.
const ROBUST_VARIABLE: &str = "ZELAZO_GL_ROBUST";

/// A context that is lost when the GPU is reset and says so, or a plain one where the platform has none.
///
/// # Safety
///
/// The window of the handle outlives the context.
pub(super) unsafe fn create_context(
    display: &Display,
    config: &Config,
    api: ContextApi,
    window: Option<RawWindowHandle>,
) -> Result<NotCurrentContext, String> {
    let attributes = |robustness| {
        ContextAttributesBuilder::new()
            .with_context_api(api)
            .with_robustness(robustness)
            .build(window)
    };
    if std::env::var(ROBUST_VARIABLE).as_deref() != Ok("0") {
        // SAFETY: the caller's contract.
        let robust = unsafe { display.create_context(config, &attributes(Robustness::RobustLoseContextOnReset)) };
        if let Ok(context) = robust {
            return Ok(context);
        }
    }
    // SAFETY: the caller's contract.
    unsafe { display.create_context(config, &attributes(Robustness::NotRobust)) }.map_err(text)
}

type GetStatus = unsafe extern "system" fn() -> u32;

/// `glGetGraphicsResetStatus` of a context.
#[derive(Clone, Copy)]
pub(super) struct ResetStatus(GetStatus);

impl ResetStatus {
    /// `None` where the driver cannot tell. The context of `gl` is current.
    pub fn of(display: &Display, level: GlLevel, gl: &glow::Context) -> Option<Self> {
        let extensions = gl.supported_extensions();
        let khronos = if level == GlLevel::Desktop {
            c"glGetGraphicsResetStatus"
        } else {
            c"glGetGraphicsResetStatusKHR"
        };
        let names: [(&str, &CStr); 3] = [
            ("GL_KHR_robustness", khronos),
            ("GL_EXT_robustness", c"glGetGraphicsResetStatusEXT"),
            ("GL_ARB_robustness", c"glGetGraphicsResetStatusARB"),
        ];
        let (_, name) = names.iter().find(|(extension, _)| extensions.contains(*extension))?;
        let address = platform::proc_address(display, level, name);
        if address.is_null() {
            return None;
        }
        // SAFETY: the driver lists the extension, so the address is that of its function, which takes nothing.
        Some(Self(unsafe {
            std::mem::transmute::<*const std::ffi::c_void, GetStatus>(address)
        }))
    }

    /// An error when the GPU was reset. The context is current on this thread.
    pub fn check(self) -> Result<(), GpuError> {
        // SAFETY: the context the function was loaded from is current (the contract of this function).
        let why = match unsafe { (self.0)() } {
            glow::NO_ERROR => return Ok(()),
            glow::GUILTY_CONTEXT_RESET => "this window's drawing hung it",
            glow::INNOCENT_CONTEXT_RESET => "another program hung it",
            _ => "for an unknown reason",
        };
        Err(GpuError::DeviceLost(format!("the GPU was reset: {why}")))
    }
}
