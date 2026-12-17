//! A Linux framebuffer device (`/dev/fb0`): what an i.MX6 with the mxc display driver has instead of KMS.

use std::{
    fs::{File, OpenOptions},
    os::fd::AsRawFd,
    ptr::NonNull,
};

use crate::{
    blit::{PixelFormat, Target},
    error::KmsError,
};

const FBIOGET_VSCREENINFO: libc::Ioctl = 0x4600;
const FBIOGET_FSCREENINFO: libc::Ioctl = 0x4602;
const FBIOPAN_DISPLAY: libc::Ioctl = 0x4606;
const FBIOBLANK: libc::Ioctl = 0x4611;
const FB_BLANK_UNBLANK: libc::c_ulong = 0;
const SUPPORTED_BITS_PER_PIXEL: u32 = 32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Bitfield {
    offset: u32,
    length: u32,
    msb_right: u32,
}

/// `struct fb_var_screeninfo` of `linux/fb.h`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct VarInfo {
    xres: u32,
    yres: u32,
    xres_virtual: u32,
    yres_virtual: u32,
    xoffset: u32,
    yoffset: u32,
    bits_per_pixel: u32,
    grayscale: u32,
    red: Bitfield,
    green: Bitfield,
    blue: Bitfield,
    transp: Bitfield,
    nonstd: u32,
    activate: u32,
    height: u32,
    width: u32,
    accel_flags: u32,
    pixclock: u32,
    left_margin: u32,
    right_margin: u32,
    upper_margin: u32,
    lower_margin: u32,
    hsync_len: u32,
    vsync_len: u32,
    sync: u32,
    vmode: u32,
    rotate: u32,
    colorspace: u32,
    reserved: [u32; 4],
}

/// `struct fb_fix_screeninfo` of `linux/fb.h`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct FixInfo {
    id: [u8; 16],
    smem_start: libc::c_ulong,
    smem_len: u32,
    kind: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: libc::c_ulong,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

/// The visible page of a framebuffer device, mapped into memory; drawn into directly (one buffer).
pub struct FbOutput {
    file: File,
    memory: NonNull<u8>,
    length: usize,
    pitch: usize,
    size: (u32, u32),
    format: PixelFormat,
    saved: VarInfo,
    name: String,
}

impl FbOutput {
    pub fn open(path: &str) -> Result<Self, KmsError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|source| KmsError::Open {
                path: path.to_owned(),
                source,
            })?;
        let mut var = VarInfo::default();
        let mut fix = FixInfo::default();
        ioctl(&file, FBIOGET_VSCREENINFO, &raw mut var)?;
        ioctl(&file, FBIOGET_FSCREENINFO, &raw mut fix)?;
        if var.bits_per_pixel != SUPPORTED_BITS_PER_PIXEL {
            return Err(KmsError::PixelFormat(var.bits_per_pixel));
        }
        let saved = var;
        if var.xoffset != 0 || var.yoffset != 0 {
            var.xoffset = 0;
            var.yoffset = 0;
            ioctl(&file, FBIOPAN_DISPLAY, &raw mut var)?;
        }
        // SAFETY: FBIOBLANK takes its argument by value; the descriptor is an open framebuffer device.
        if unsafe { libc::ioctl(file.as_raw_fd(), FBIOBLANK, FB_BLANK_UNBLANK) } < 0 {
            log::debug!("FBIOBLANK: {}", std::io::Error::last_os_error());
        }
        let pitch = fix.line_length as usize;
        let length = fix.smem_len as usize;
        if pitch * var.yres as usize > length {
            return Err(KmsError::Display(std::io::Error::other(
                "the framebuffer is smaller than its visible page",
            )));
        }
        // SAFETY: a shared mapping of the device's memory as the kernel reports its length; nothing else in this
        // process maps it, and it is unmapped once in `drop`.
        let memory = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if memory == libc::MAP_FAILED {
            return Err(KmsError::Display(std::io::Error::last_os_error()));
        }
        let memory = NonNull::new(memory.cast::<u8>())
            .ok_or_else(|| KmsError::Display(std::io::Error::other("mmap returned null")))?;
        let format = PixelFormat {
            red_shift: var.red.offset,
            green_shift: var.green.offset,
            blue_shift: var.blue.offset,
            opaque: PixelFormat::opaque_alpha(var.transp.offset, var.transp.length),
        };
        let id_end = fix.id.iter().position(|&byte| byte == 0).unwrap_or(fix.id.len());
        Ok(Self {
            file,
            memory,
            length,
            pitch,
            size: (var.xres, var.yres),
            format,
            saved,
            name: String::from_utf8_lossy(fix.id.get(..id_end).unwrap_or_default()).into_owned(),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn describe(&self) -> String {
        format!(
            "framebuffer {} {}x{}, 32-bit pixels (red at bit {}, green {}, blue {}), one buffer",
            self.name, self.size.0, self.size.1, self.format.red_shift, self.format.green_shift, self.format.blue_shift
        )
    }

    pub fn target(&mut self) -> Target<'_> {
        // SAFETY: `memory` is a live mapping of `length` bytes owned by `self`, borrowed mutably for the target's life.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.memory.as_ptr(), self.length) };
        Target {
            pixels,
            pitch: self.pitch,
            size: (self.size.0 as usize, self.size.1 as usize),
            format: self.format,
        }
    }
}

impl Drop for FbOutput {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `open`, unmapped once; no slice of it outlives `self`.
        unsafe { libc::munmap(self.memory.as_ptr().cast(), self.length) };
        let mut saved = self.saved;
        if (saved.xoffset != 0 || saved.yoffset != 0)
            && let Err(error) = ioctl(&self.file, FBIOPAN_DISPLAY, &raw mut saved)
        {
            log::warn!("could not pan the framebuffer back: {error}");
        }
    }
}

fn ioctl<T>(file: &File, request: libc::Ioctl, argument: *mut T) -> Result<(), KmsError> {
    // SAFETY: every request used here reads or writes exactly one `T` of the layout `linux/fb.h` gives it, and
    // `argument` points to one that lives for the call.
    if unsafe { libc::ioctl(file.as_raw_fd(), request, argument) } < 0 {
        return Err(KmsError::Display(std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_info_structs_have_the_kernels_sizes() {
        assert_eq!(size_of::<VarInfo>(), 160);
        assert_eq!(
            size_of::<FixInfo>(),
            if size_of::<libc::c_ulong>() == 8 { 80 } else { 68 }
        );
    }
}
