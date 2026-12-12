//! Frames in a decoder's DMA-BUF imported into Vulkan, one texture per plane, so the wgpu renderer converts them as
//! it converts a decoder's own textures, without a copy through RAM.

use wgpu::Device;
use zelazo_video::VideoFrame;

/// The Vulkan extensions `import` needs; wgpu-hal enables them itself when the adapter has them.
#[cfg(target_os = "linux")]
const EXTENSIONS: [&std::ffi::CStr; 3] = [
    c"VK_KHR_external_memory_fd",
    c"VK_EXT_external_memory_dma_buf",
    c"VK_EXT_image_drm_format_modifier",
];

#[cfg(target_os = "linux")]
pub(crate) fn imports(device: &Device) -> bool {
    use wgpu::hal;

    // SAFETY: the guard is dropped before this returns.
    let Some(hal_device) = (unsafe { device.as_hal::<hal::api::Vulkan>() }) else {
        return false;
    };
    let enabled = hal_device.enabled_device_extensions();
    EXTENSIONS.iter().all(|wanted| enabled.contains(wanted))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn imports(_device: &Device) -> bool {
    false
}

/// The planes of a frame whose surface lies in a DMA-BUF as textures of `device`, as `WgpuPlanes` would hold them;
/// `None` when the device cannot import it or the driver refuses a plane.
#[cfg(target_os = "linux")]
pub(crate) fn import(device: &Device, frame: &VideoFrame) -> Option<Vec<wgpu::Texture>> {
    use std::os::fd::BorrowedFd;

    use wgpu::hal::{self, Device as _};

    if !imports(device) {
        return None;
    }
    let dma_buf = frame.surface()?.dma_buf()?;
    let format = frame.format();
    if dma_buf.planes.len() != format.plane_count() {
        return None;
    }
    // SAFETY: the guard is dropped before the device is used through wgpu again.
    let hal_device = unsafe { device.as_hal::<hal::api::Vulkan>() }?;
    let mut hal_textures = Vec::with_capacity(dma_buf.planes.len());
    for (index, plane) in dma_buf.planes.iter().enumerate() {
        let texel = match format.texel_bytes(index) {
            1 => wgpu::TextureFormat::R8Unorm,
            2 => wgpu::TextureFormat::Rg8Unorm,
            _ => break,
        };
        let (width, height) = format.plane_size(index, frame.width(), frame.height());
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        // SAFETY: the surface keeps its descriptors open while the frame lives; Vulkan gets a duplicate of its own.
        let Ok(fd) = unsafe { BorrowedFd::borrow_raw(plane.fd) }.try_clone_to_owned() else {
            break;
        };
        let description = hal::TextureDescriptor {
            label: Some("zelazo DMA-BUF plane"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: texel,
            usage: wgpu::TextureUses::RESOURCE,
            memory_flags: hal::MemoryFlags::empty(),
            view_formats: Vec::new(),
            texture_binding_view_dimension: None,
        };
        // SAFETY: the device has the DMA-BUF feature, and modifier, pitch and offset describe the plane as the
        // decoder wrote it.
        let imported = unsafe {
            hal_device.texture_from_dmabuf_fd(
                fd,
                &description,
                dma_buf.modifier,
                u64::from(plane.pitch),
                u64::from(plane.offset),
            )
        };
        let Ok(texture) = imported else {
            break;
        };
        hal_textures.push((texture, size, texel));
    }
    if hal_textures.len() < dma_buf.planes.len() {
        for (texture, ..) in hal_textures {
            // SAFETY: made on this device above and never handed to wgpu.
            unsafe { hal_device.destroy_texture(texture) };
        }
        return None;
    }
    drop(hal_device);
    let textures = hal_textures
        .into_iter()
        .map(|(texture, size, texel)| {
            // SAFETY: made on this device with this description; the decoder finished writing it before handing
            // the frame over.
            unsafe {
                device.create_texture_from_hal::<hal::api::Vulkan>(
                    texture,
                    &wgpu::TextureDescriptor {
                        label: Some("zelazo DMA-BUF plane"),
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: texel,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::TextureUses::RESOURCE,
                    true,
                )
            }
        })
        .collect();
    Some(textures)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn import(_device: &Device, _frame: &VideoFrame) -> Option<Vec<wgpu::Texture>> {
    None
}
