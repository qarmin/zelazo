use std::sync::Arc;

use wgpu::{Adapter, Device, Instance, Queue, Surface};
use zelazo_video::RenderDevice;

use crate::{
    error::{Attempt, GpuError},
    fault::Fault,
    native::WgpuDevice,
};

/// `ZELAZO_GPU_SOFTWARE=1`: only a software adapter (WARP under DirectX 12, lavapipe or llvmpipe elsewhere), as on a
/// remote desktop or a virtual machine without a GPU, and a way around a broken driver.
pub const SOFTWARE_VARIABLE: &str = "ZELAZO_GPU_SOFTWARE";

fn software_only() -> bool {
    std::env::var(SOFTWARE_VARIABLE).as_deref() == Ok("1")
}

/// The backends a window tries, in order, with whether the try asks for a software adapter. `WGPU_BACKEND` replaces
/// the list with what it names, as wgpu itself would; `ZELAZO_GPU_SOFTWARE=1` keeps only the software tries.
pub fn window_plan() -> Vec<(String, wgpu::Backends, bool)> {
    if software_only() {
        return software_plan()
            .into_iter()
            .map(|(name, backends, software)| {
                let name = format!("{name}, software only ({SOFTWARE_VARIABLE}=1)");
                (name, backends, software)
            })
            .collect();
    }
    full_plan()
}

/// Only the software adapter, for a window whose graphics card failed.
pub fn software_plan() -> Vec<(String, wgpu::Backends, bool)> {
    let widest = full_plan().pop();
    widest
        .map(|(name, backends, _)| (name, backends, true))
        .into_iter()
        .collect()
}

fn full_plan() -> Vec<(String, wgpu::Backends, bool)> {
    if cfg!(target_family = "wasm") {
        return vec![
            ("WebGPU".to_owned(), wgpu::Backends::BROWSER_WEBGPU, false),
            ("WebGL 2".to_owned(), wgpu::Backends::GL, false),
        ];
    }
    if let Some(chosen) = wgpu::Backends::from_env() {
        let named = std::env::var("WGPU_BACKEND").unwrap_or_default();
        return vec![(format!("WGPU_BACKEND={named}"), chosen, false)];
    }
    let primary: &[(&str, wgpu::Backends)] = if cfg!(target_os = "macos") {
        &[("Metal", wgpu::Backends::METAL)]
    } else if cfg!(target_os = "windows") {
        &[
            ("DirectX 12", wgpu::Backends::DX12),
            ("Vulkan", wgpu::Backends::VULKAN),
            ("GL (OpenGL / GLES 3)", wgpu::Backends::GL),
        ]
    } else {
        &[
            ("Vulkan", wgpu::Backends::VULKAN),
            ("GL (OpenGL / GLES 3)", wgpu::Backends::GL),
        ]
    };
    let all = primary
        .iter()
        .fold(wgpu::Backends::empty(), |all, (_, backends)| all | *backends);
    primary
        .iter()
        .map(|(name, backends)| ((*name).to_owned(), *backends, false))
        .chain(std::iter::once(("a software adapter".to_owned(), all, true)))
        .collect()
}

/// The limits the renderers need, which every GLES 3 adapter has (no compute, as the GLES 3.0 of Vivante GPUs),
/// with the adapter's own texture sizes and alignments. `Limits::default()` asks for compute workgroups that such an
/// adapter lacks, and the device is refused.
fn required_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits::downlevel_webgl2_defaults()
        .using_resolution(adapter.clone())
        .using_alignment(adapter.clone())
}

/// One adapter and its device; everything that draws shares it.
pub struct Gpu {
    pub instance: Instance,
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
    fault: Fault,
}

impl Gpu {
    pub fn instance() -> Instance {
        Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
    }

    /// A device without a window, for offscreen rendering and tests.
    #[cfg(not(target_family = "wasm"))]
    pub fn headless() -> Result<Self, GpuError> {
        pollster::block_on(Self::with_adapter(Self::instance(), None, software_only()))
    }

    /// One headless device for the whole process, for tests that run in parallel. Creating devices on several
    /// threads at once crashed now and then inside the Vulkan loader and its validation layer (seen with lavapipe:
    /// 1 run in 40 under load); a device is safe to share between threads.
    #[cfg(not(target_family = "wasm"))]
    pub fn shared_headless() -> Result<&'static Self, GpuError> {
        static SHARED: std::sync::OnceLock<Result<Gpu, String>> = std::sync::OnceLock::new();
        SHARED
            .get_or_init(|| Self::headless().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|error| GpuError::NoAdapter(error.clone()))
    }

    /// A device that can present to `surface`.
    #[cfg(not(target_family = "wasm"))]
    pub fn new(instance: Instance, surface: Option<&Surface<'_>>) -> Result<Self, GpuError> {
        pollster::block_on(Self::with_adapter(instance, surface, false))
    }

    /// The first backend of `plan` that gives a surface, an adapter that presents to it and a device; every try is
    /// reported, the failed ones with their error. `instance` makes an instance for some backends, `surface` the
    /// window's surface on it.
    #[cfg(not(target_family = "wasm"))]
    pub fn for_window<'window>(
        plan: &[(String, wgpu::Backends, bool)],
        instance: impl Fn(wgpu::Backends) -> Instance,
        surface: impl Fn(&Instance) -> Result<Surface<'window>, String>,
    ) -> (Option<(Self, Surface<'window>)>, Vec<Attempt>) {
        pollster::block_on(Self::for_window_async(plan, instance, surface))
    }

    /// `for_window` for a browser, where the adapter and the device come from promises that only the page's own
    /// event loop can settle, so nothing may block on them.
    pub async fn for_window_async<'window>(
        plan: &[(String, wgpu::Backends, bool)],
        instance: impl Fn(wgpu::Backends) -> Instance,
        surface: impl Fn(&Instance) -> Result<Surface<'window>, String>,
    ) -> (Option<(Self, Surface<'window>)>, Vec<Attempt>) {
        let mut attempts = Vec::new();
        for (name, backends, software) in plan {
            let instance = instance(*backends);
            // A canvas keeps the kind of context it first gave: a WebGPU surface made before the adapter is known to
            // exist would leave nothing for WebGL 2 to draw on, so WebGPU finds its adapter first.
            let found = if cfg!(target_family = "wasm") && !backends.contains(wgpu::Backends::GL) {
                match Self::with_adapter(instance, None, *software).await {
                    Ok(gpu) => surface(&gpu.instance).map(|surface| (gpu, surface)),
                    Err(error) => Err(error.to_string()),
                }
            } else {
                match surface(&instance) {
                    Ok(surface) => Self::with_adapter(instance, Some(&surface), *software)
                        .await
                        .map(|gpu| (gpu, surface))
                        .map_err(|error| error.to_string()),
                    Err(error) => Err(error),
                }
            };
            match found {
                Ok((gpu, surface)) => {
                    gpu.fault.watch(&gpu.device);
                    attempts.push(Attempt {
                        backend: name.clone(),
                        outcome: Ok(gpu.describe()),
                    });
                    return (Some((gpu, surface)), attempts);
                }
                Err(error) => attempts.push(Attempt {
                    backend: name.clone(),
                    outcome: Err(error),
                }),
            }
        }
        (None, attempts)
    }

    async fn with_adapter(instance: Instance, surface: Option<&Surface<'_>>, software: bool) -> Result<Self, GpuError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                // Desktop-first: with an integrated and a discrete GPU the discrete one draws; WGPU_POWER_PREF=low overrides.
                power_preference: wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance),
                force_fallback_adapter: software,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .map_err(|error| GpuError::NoAdapter(error.to_string()))?;
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("zelazo"),
            required_features: adapter.features() & crate::timer::TIMER_FEATURES,
            required_limits: required_limits(&adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        };
        let (device, queue) = adapter
            .request_device(&descriptor)
            .await
            .map_err(|error| GpuError::NoDevice(error.to_string()))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            fault: Fault::default(),
        })
    }

    /// What went wrong on the device of a window since this was asked last: the device is lost, or refused something.
    /// Without a window wgpu's own handler is in place, which panics, so a test hears of it.
    pub fn take_fault(&self) -> Option<GpuError> {
        self.fault.take()
    }

    /// Whether the device can draw a picture of this size.
    pub fn fits(&self, (width, height): (u32, u32)) -> Result<(), GpuError> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if width.max(height) > limit {
            return Err(GpuError::TooLarge { width, height, limit });
        }
        Ok(())
    }

    /// Why a window drawn by this adapter would show nothing, when that is known. Vivante's EGL on Wayland
    /// (i.MX6 GC2000+) never attaches a buffer for the single-buffered window surface wgpu's GL backend makes
    /// (`EXTERNAL_DEPS.md` wgpu).
    pub fn blank_window(&self) -> Option<&'static str> {
        let info = self.adapter.get_info();
        (info.backend == wgpu::Backend::Gl && info.name.to_ascii_lowercase().contains("vivante"))
            .then_some("wgpu's GL surface stays blank on Vivante GPUs")
    }

    /// Backend, adapter name and kind, for logs and `stats`.
    pub fn describe(&self) -> String {
        let info = self.adapter.get_info();
        format!("{:?} on {} ({:?})", info.backend, info.name, info.device_type)
    }

    /// The adapter as a decoder sees it: its name and, where Linux lists its PCI address, its DRM render node.
    pub fn render_device(&self) -> RenderDevice {
        let info = self.adapter.get_info();
        let by_path = format!("/dev/dri/by-path/pci-{}-render", info.device_pci_bus_id);
        let drm_render_node = (!info.device_pci_bus_id.is_empty())
            .then(|| std::fs::canonicalize(by_path).ok())
            .flatten();
        RenderDevice {
            description: self.describe(),
            drm_render_node,
            imports_dma_buf: crate::scene::dmabuf::imports(&self.device),
            native: Some(Arc::new(WgpuDevice {
                device: self.device.clone(),
                queue: self.queue.clone(),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::required_limits;

    #[test]
    fn a_gles3_adapter_without_compute_gets_its_device() {
        let vivante = wgpu::Limits {
            max_texture_dimension_2d: 8192,
            max_compute_workgroup_size_y: 128,
            ..wgpu::Limits::downlevel_webgl2_defaults()
        };
        let required = required_limits(&vivante);
        assert!(required.check_limits(&vivante));
        assert_eq!(required.max_texture_dimension_2d, 8192);
        assert!(!wgpu::Limits::default().check_limits(&vivante));
    }
}
