//! What a window reports when it opens, to the application's logger or else stderr (stdout belongs to the protocol): the system, the
//! environment variables that change how a window is made, every graphics backend tried with its error, and what
//! draws in the end. Much of what makes a window slow or fail on one machine shows here.

use std::fmt::Write as _;

use crate::{
    gfx::{Gfx, describe_attempt},
    options::WindowOptions,
};

/// Environment variables that steer winit, wgpu, the GL and Vulkan drivers, and zelazo itself.
const STEERING: [&str; 36] = [
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XDG_SESSION_TYPE",
    "WINIT_UNIX_BACKEND",
    "WINIT_X11_SCALE_FACTOR",
    "WGPU_BACKEND",
    "WGPU_ADAPTER_NAME",
    "WGPU_POWER_PREF",
    "VK_ICD_FILENAMES",
    "VK_DRIVER_FILES",
    "MESA_LOADER_DRIVER_OVERRIDE",
    "LIBGL_ALWAYS_SOFTWARE",
    "EGL_PLATFORM",
    "GPU_VIV_EXT_RESOLVE",
    "GALLIUM_DRIVER",
    "DRI_PRIME",
    "__NV_PRIME_RENDER_OFFLOAD",
    "__GLX_VENDOR_LIBRARY_NAME",
    "ZELAZO_RENDERER",
    "ZELAZO_GL_API",
    "ZELAZO_GPU_SOFTWARE",
    "ZELAZO_GL_PROGRAM_CACHE",
    "ZELAZO_GL_ROBUST",
    "ZELAZO_HIGH_CONTRAST",
    "ZELAZO_RENDER_THREAD",
    crate::fallback::FAIL_VARIABLE,
    "ZELAZO_PARTIAL_PRESENT",
    "ZELAZO_SYSTEM_FONTS",
    "ZELAZO_CARET_BLINK",
    "ZELAZO_MIDDLE_SCROLL",
    "ZELAZO_CLOCK",
    "ZELAZO_DEBUG_OVERLAY",
    "ZELAZO_CHECK_MEMORY",
    "ZELAZO_QUIET",
    crate::slow_watch::SLOW_FRAME_ENV,
    zelazo_app::MESSAGE_LOG_ENV,
];

fn file_line(path: &str, prefix: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix(prefix))
        .map(|value| value.trim().trim_matches('"').trim_start_matches(':').trim().to_owned())
}

/// The processor's own name where there is no `/proc/cpuinfo` (Windows, macOS on Intel).
#[cfg(target_arch = "x86_64")]
fn cpu_brand() -> Option<String> {
    use std::arch::x86_64::__cpuid;

    const BRAND_LEAVES: [u32; 3] = [0x8000_0002, 0x8000_0003, 0x8000_0004];
    if __cpuid(0x8000_0000).eax < BRAND_LEAVES[2] {
        return None;
    }
    let bytes: Vec<u8> = BRAND_LEAVES
        .iter()
        .flat_map(|&leaf| {
            let registers = __cpuid(leaf);
            [registers.eax, registers.ebx, registers.ecx, registers.edx]
        })
        .flat_map(u32::to_le_bytes)
        .take_while(|&byte| byte != 0)
        .collect();
    let brand = String::from_utf8_lossy(&bytes).trim().to_owned();
    (!brand.is_empty()).then_some(brand)
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_brand() -> Option<String> {
    None
}

fn cpu_level() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx512f") {
            return "x86-64-v4 (AVX-512)";
        }
        if is_x86_feature_detected!("avx2") {
            return "x86-64-v3 (AVX2)";
        }
        if is_x86_feature_detected!("sse4.2") {
            return "x86-64-v2";
        }
        "x86-64"
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        std::env::consts::ARCH
    }
}

/// The system and the build: one line each.
pub fn system(title: &str) -> Vec<String> {
    let os = file_line("/etc/os-release", "PRETTY_NAME=").unwrap_or_else(|| std::env::consts::OS.to_owned());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map_or_else(|_| String::new(), |k| format!(", kernel {}", k.trim()));
    let cpu = file_line("/proc/cpuinfo", "model name")
        .or_else(cpu_brand)
        .unwrap_or_else(|| "unknown CPU".to_owned());
    let threads = std::thread::available_parallelism().map_or(0, std::num::NonZero::get);
    let mode = if cfg!(debug_assertions) {
        "debug build: a lot slower than release"
    } else {
        "release build"
    };
    vec![
        format!("{title} on zelazo {}, {mode}", env!("CARGO_PKG_VERSION")),
        format!("system: {os}{kernel}, {}", std::env::consts::ARCH),
        format!("cpu: {cpu}, {threads} threads, {}", cpu_level()),
    ]
}

/// The steering variables that are set; the rest are left at their defaults.
pub fn environment() -> Vec<String> {
    let set: Vec<String> = STEERING
        .iter()
        .filter_map(|name| std::env::var(name).ok().map(|value| format!("{name}={value}")))
        .collect();
    if set.is_empty() {
        vec!["environment: none of the variables that steer the window is set".to_owned()]
    } else {
        vec![format!("environment: {}", set.join(" "))]
    }
}

/// The graphics: windowing, every backend tried, what is used and what draws.
pub fn graphics(gfx: &Gfx, windowing: &str, asked: (u32, u32), scale: f64) -> Vec<String> {
    let mut lines = vec![
        format!("windowing: {windowing}"),
        format!(
            "size: asked {}x{} (physical {}x{}), got {}x{} physical",
            asked.0,
            asked.1,
            physical(asked.0, scale),
            physical(asked.1, scale),
            gfx.size.0,
            gfx.size.1
        ),
    ];
    for (index, attempt) in gfx.attempts.iter().enumerate() {
        lines.push(format!("graphics try {}: {}", index + 1, describe_attempt(attempt)));
    }
    lines.push(format!("graphics used: {}", gfx.backend));
    lines.push(format!(
        "drawing: {}, frames {}, scale {}",
        gfx.drawing,
        if gfx.link.threaded() {
            "on a render thread"
        } else {
            "on the window's thread"
        },
        gfx.window.scale_factor()
    ));
    let node = gfx
        .device
        .drm_render_node
        .as_ref()
        .map_or_else(|| "unknown".to_owned(), |node| node.display().to_string());
    let taken = match (gfx.device.imports_dma_buf, gfx.device.native.is_some()) {
        (true, _) => "DMA-BUF frames and textures an application makes in this context imported",
        (false, true) => "textures of this device drawn as they are, DMA-BUF frames copied through RAM",
        (false, false) => "frames of GPU surfaces copied through RAM",
    };
    lines.push(format!("video from decoders: render node {node}, {taken}"));
    lines
}

/// Pixels of the screen for `units` of layout at `scale`, as the window is asked for them.
pub fn physical(units: u32, scale: f64) -> u32 {
    (f64::from(units) * scale).round() as u32
}

/// A window that is not resizable and got another size than it asked for shows its fixed layout cut or with an
/// empty band: the compositor shrank it (a screen too small for it and its title bar) or a scale changed it.
pub fn size_warning(asked: (u32, u32), scale: f64, got: (u32, u32)) -> Option<String> {
    let expected = (physical(asked.0, scale), physical(asked.1, scale));
    (expected != got).then(|| {
        format!(
            "the window is {}x{} physical pixels, not the asked {}x{}: a fixed layout is cut or padded by {}x{} \
             (a screen too small for the window and its title bar, or a scale the layout does not follow)",
            got.0,
            got.1,
            expected.0,
            expected.1,
            i64::from(expected.0) - i64::from(got.0),
            i64::from(expected.1) - i64::from(got.1)
        )
    })
}

/// Hands the lines to the application's logger (`log`, target `zelazo`), so they land in its log files with the rest;
/// without a logger they go to stderr, with `WindowOptions::startup_report` to that function. A failed start is a
/// warning, the rest is info. `ZELAZO_QUIET` silences all of them.
pub fn print(options: &WindowOptions, lines: &[String], failed: bool) {
    tell(options.startup_report, lines, failed);
}

/// `WindowOptions::startup_report`.
pub(crate) type Report = Option<fn(&[String], bool)>;

/// `print` for what has no options at hand.
pub(crate) fn tell(report: Report, lines: &[String], failed: bool) {
    if std::env::var_os("ZELAZO_QUIET").is_some() {
        return;
    }
    if let Some(report) = report {
        report(lines, failed);
        return;
    }
    if log::max_level() == log::LevelFilter::Off {
        to_stderr(lines);
        return;
    }
    let level = if failed { log::Level::Warn } else { log::Level::Info };
    for line in lines {
        log::log!(target: "zelazo", level, "{line}");
    }
}

#[expect(
    clippy::print_stderr,
    reason = "without a logger the startup report is for the terminal the application runs in"
)]
fn to_stderr(lines: &[String]) {
    let mut out = String::new();
    for line in lines {
        let _ = writeln!(out, "[zelazo] {line}");
    }
    eprint!("{out}");
}

#[expect(
    clippy::print_stderr,
    reason = "without a logger what the window finds is reported to the terminal the application runs in"
)]
pub(crate) fn warn(line: &str) {
    if log::max_level() == log::LevelFilter::Off {
        eprintln!("[zelazo] {line}");
    } else {
        log::warn!(target: "zelazo", "{line}");
    }
}
