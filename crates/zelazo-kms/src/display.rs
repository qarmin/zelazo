use std::{
    fs::{File, OpenOptions},
    os::fd::{AsFd, BorrowedFd},
};

use drm::{
    buffer::DrmFourcc,
    control::{Device as ControlDevice, connector, crtc, dumbbuffer::DumbBuffer, framebuffer},
};

use crate::error::KmsError;

const BITS_PER_PIXEL: u32 = 32;
const COLOR_DEPTH: u32 = 24;
const BYTES_PER_PIXEL: usize = 4;

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl ControlDevice for Card {}

/// One output of a DRM device showing one dumb buffer in the connector's preferred mode.
pub struct Display {
    card: Card,
    buffer: Option<DumbBuffer>,
    framebuffer: framebuffer::Handle,
    crtc: crtc::Handle,
    connector: connector::Handle,
    saved: Option<crtc::Info>,
    size: (u32, u32),
}

impl Display {
    pub fn open(path: &str) -> Result<Self, KmsError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|source| KmsError::Open {
                path: path.to_owned(),
                source,
            })?;
        let card = Card(file);
        let resources = card.resource_handles().map_err(KmsError::Display)?;
        let connector = resources
            .connectors()
            .iter()
            .filter_map(|handle| card.get_connector(*handle, true).ok())
            .find(|info| info.state() == connector::State::Connected && !info.modes().is_empty())
            .ok_or(KmsError::NoOutput)?;
        let mode = *connector
            .modes()
            .iter()
            .find(|mode| mode.mode_type().contains(drm::control::ModeTypeFlags::PREFERRED))
            .or_else(|| connector.modes().first())
            .ok_or(KmsError::NoOutput)?;
        let crtc = connector
            .current_encoder()
            .and_then(|encoder| card.get_encoder(encoder).ok())
            .and_then(|encoder| encoder.crtc())
            .or_else(|| resources.crtcs().first().copied())
            .ok_or(KmsError::NoOutput)?;
        let saved = card.get_crtc(crtc).ok();
        let (width, height) = mode.size();
        let size = (u32::from(width), u32::from(height));
        let buffer = card
            .create_dumb_buffer(size, DrmFourcc::Xrgb8888, BITS_PER_PIXEL)
            .map_err(KmsError::Display)?;
        let framebuffer = card
            .add_framebuffer(&buffer, COLOR_DEPTH, BITS_PER_PIXEL)
            .map_err(KmsError::Display)?;
        card.set_crtc(crtc, Some(framebuffer), (0, 0), &[connector.handle()], Some(mode))
            .map_err(KmsError::Display)?;
        Ok(Self {
            card,
            buffer: Some(buffer),
            framebuffer,
            crtc,
            connector: connector.handle(),
            saved,
            size,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Copies RGBA rows `rows` of a frame of this display's size into the scanout buffer as XRGB.
    pub fn present(&mut self, rgba: &[u8], rows: std::ops::Range<usize>) -> Result<(), KmsError> {
        let Some(buffer) = self.buffer.as_mut() else {
            return Ok(());
        };
        let pitch = drm::buffer::Buffer::pitch(buffer) as usize;
        let width = self.size.0 as usize;
        let mut mapping = self.card.map_dumb_buffer(buffer).map_err(KmsError::Display)?;
        for row in rows {
            let (Some(from), Some(to)) = (
                rgba.get(row * width * BYTES_PER_PIXEL..(row + 1) * width * BYTES_PER_PIXEL),
                mapping.get_mut(row * pitch..row * pitch + width * BYTES_PER_PIXEL),
            ) else {
                continue;
            };
            for (target, source) in to
                .as_chunks_mut::<BYTES_PER_PIXEL>()
                .0
                .iter_mut()
                .zip(from.as_chunks::<BYTES_PER_PIXEL>().0)
            {
                let rgba = u32::from_le_bytes(*source);
                *target = ((rgba & 0xff) << 16 | rgba & 0xff00 | (rgba >> 16) & 0xff).to_le_bytes();
            }
        }
        Ok(())
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        if let Some(saved) = &self.saved {
            let restored = self.card.set_crtc(
                self.crtc,
                saved.framebuffer(),
                saved.position(),
                &[self.connector],
                saved.mode(),
            );
            if let Err(error) = restored {
                log::warn!("could not restore the previous mode: {error}");
            }
        }
        drop(self.card.destroy_framebuffer(self.framebuffer));
        if let Some(buffer) = self.buffer.take() {
            drop(self.card.destroy_dumb_buffer(buffer));
        }
    }
}
