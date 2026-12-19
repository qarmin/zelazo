use std::{
    fs::{File, OpenOptions},
    os::fd::{AsFd, BorrowedFd},
};

use drm::{
    buffer::DrmFourcc,
    control::{Device as ControlDevice, connector, crtc, dumbbuffer::DumbBuffer, framebuffer},
};

use crate::{
    blit::{self, PixelFormat, Target},
    error::KmsError,
    rotation::Rotation,
};

const BITS_PER_PIXEL: u32 = 32;
const COLOR_DEPTH: u32 = 24;

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl ControlDevice for Card {}

/// One output of a DRM device showing one dumb buffer in the connector's preferred mode.
pub struct DrmOutput {
    card: Card,
    buffer: Option<DumbBuffer>,
    framebuffer: framebuffer::Handle,
    crtc: crtc::Handle,
    connector: connector::Handle,
    saved: Option<crtc::Info>,
    size: (u32, u32),
}

impl DrmOutput {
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

    pub fn describe(&self) -> String {
        format!("DRM/KMS {}x{}, one XRGB8888 dumb buffer", self.size.0, self.size.1)
    }

    /// Copies rows `rows` of an RGBA frame of `app` size into the scanout buffer, turned by `rotation`.
    pub fn present(
        &mut self,
        rgba: &[u8],
        app: (usize, usize),
        rows: std::ops::Range<usize>,
        rotation: Rotation,
    ) -> Result<(), KmsError> {
        let Some(buffer) = self.buffer.as_mut() else {
            return Ok(());
        };
        let pitch = drm::buffer::Buffer::pitch(buffer) as usize;
        let size = (self.size.0 as usize, self.size.1 as usize);
        let mut mapping = self.card.map_dumb_buffer(buffer).map_err(KmsError::Display)?;
        let mut target = Target {
            pixels: &mut mapping,
            pitch,
            size,
            format: PixelFormat::XRGB,
        };
        blit::copy(&mut target, rgba, app, rows, rotation);
        Ok(())
    }
}

impl Drop for DrmOutput {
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
