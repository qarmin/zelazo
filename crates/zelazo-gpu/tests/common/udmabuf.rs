//! A real DMA-BUF made by the kernel's udmabuf from a sealed memfd, which a hardware driver imports as it would a
//! decoder's buffer (a plain file stands in only on llvmpipe, which maps any descriptor).

use std::{
    io::Write,
    os::fd::{AsRawFd, FromRawFd},
};

#[repr(C)]
struct UdmabufCreate {
    memfd: u32,
    flags: u32,
    offset: u64,
    size: u64,
}

// _IOW('u', 0x42, struct udmabuf_create) and UDMABUF_FLAGS_CLOEXEC from linux/udmabuf.h.
const UDMABUF_CREATE: libc::c_ulong = 0x4018_7542;
const UDMABUF_FLAGS_CLOEXEC: u32 = 1;

/// A DMA-BUF holding `bytes`; `None` where `/dev/udmabuf` cannot be opened or refuses.
pub fn holding(bytes: &[u8]) -> Option<std::fs::File> {
    let device = std::fs::File::options()
        .read(true)
        .write(true)
        .open("/dev/udmabuf")
        .ok()?;
    let size = bytes.len().div_ceil(4096) * 4096;
    // SAFETY: a NUL-terminated name and valid flags; the descriptor is owned by the File made of it at once.
    let raw = unsafe { libc::memfd_create(c"zelazo-udmabuf".as_ptr(), libc::MFD_ALLOW_SEALING | libc::MFD_CLOEXEC) };
    if raw < 0 {
        return None;
    }
    // SAFETY: `raw` is a fresh descriptor nothing else owns.
    let mut memory = unsafe { std::fs::File::from_raw_fd(raw) };
    memory.set_len(size as u64).ok()?;
    memory.write_all(bytes).ok()?;
    // SAFETY: fcntl on a descriptor this function owns; udmabuf takes only a memfd sealed against shrinking.
    if unsafe { libc::fcntl(memory.as_raw_fd(), libc::F_ADD_SEALS, libc::F_SEAL_SHRINK) } < 0 {
        return None;
    }
    let create = UdmabufCreate {
        memfd: u32::try_from(memory.as_raw_fd()).ok()?,
        flags: UDMABUF_FLAGS_CLOEXEC,
        offset: 0,
        size: size as u64,
    };
    // SAFETY: the request and argument layout of linux/udmabuf.h; the result is a new descriptor or -1.
    let dma_buf = unsafe { libc::ioctl(device.as_raw_fd(), UDMABUF_CREATE, &raw const create) };
    // SAFETY: a fresh descriptor the ioctl returned, owned by nothing else.
    (dma_buf >= 0).then(|| unsafe { std::fs::File::from_raw_fd(dma_buf) })
}
