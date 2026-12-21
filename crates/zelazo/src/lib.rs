//! One dependency for a zelazo application: the crates of the framework under short names, and the cargo features
//! that decide which of them and which of their optional parts are built.

#[cfg(all(feature = "android", target_os = "android"))]
pub mod android {
    pub use jni_high::{AndroidContext, BridgeError, BridgeResult, android::*};
    pub use zelazo_shell::{
        AndroidApp,
        android::{run, run_with},
    };
}
pub use zelazo_app as app;
pub use zelazo_behavior as behavior;
#[cfg(feature = "film")]
pub use zelazo_film as film;
#[cfg(feature = "gpu")]
pub use zelazo_gpu as gpu;
#[cfg(feature = "i18n")]
pub use zelazo_i18n as i18n;
pub use zelazo_ir as ir;
pub use zelazo_layout as layout;
#[cfg(feature = "protocol")]
pub use zelazo_protocol as protocol;
pub use zelazo_raster_cpu as raster;
pub use zelazo_scene as scene;
#[cfg(feature = "shell")]
pub use zelazo_shell as shell;
#[cfg(feature = "svg")]
pub use zelazo_svg as svg;
#[cfg(feature = "test")]
pub use zelazo_test as test;
pub use zelazo_text as text;
pub use zelazo_text_core as text_core;
pub use zelazo_theme as theme;
pub use zelazo_video as video;
pub use zelazo_widgets as widgets;

/// What an application hands to the renderers while it runs: pictures changed from any thread and SVG icons.
pub mod assets {
    pub use zelazo_raster_cpu::SharedAssets;
    pub use zelazo_scene::Rgba8Image;
    #[cfg(feature = "svg")]
    pub use zelazo_svg::{SvgAssets, SvgFiles};
}
