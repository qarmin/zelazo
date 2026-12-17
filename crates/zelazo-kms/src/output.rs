use std::{ops::Range, path::Path};

use crate::{blit, drm_output::DrmOutput, error::KmsError, fb_output::FbOutput, rotation::Rotation};

const DEFAULT_DRM_DEVICE: &str = "/dev/dri/card0";
const DEFAULT_FB_DEVICE: &str = "/dev/fb0";
const DRM_VARIABLE: &str = "ZELAZO_DRM_DEVICE";
const FB_VARIABLE: &str = "ZELAZO_FB_DEVICE";

/// Where the frames go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Output {
    /// `ZELAZO_FB_DEVICE` when set, else DRM/KMS on `ZELAZO_DRM_DEVICE` or `/dev/dri/card0`, else the framebuffer
    /// device `/dev/fb0` (a DRM node without modesetting, such as the i.MX6's GPU, says so and is passed over).
    #[default]
    Auto,
    Drm(String),
    Framebuffer(String),
}

/// The screen the application draws on: a DRM/KMS output or a framebuffer device.
pub enum Display {
    Drm(DrmOutput),
    Framebuffer(FbOutput),
}

impl Display {
    pub fn open(output: &Output) -> Result<Self, KmsError> {
        match output {
            Output::Drm(path) => Ok(Self::Drm(DrmOutput::open(path)?)),
            Output::Framebuffer(path) => Ok(Self::Framebuffer(FbOutput::open(path)?)),
            Output::Auto => {
                if let Ok(path) = std::env::var(FB_VARIABLE) {
                    return Ok(Self::Framebuffer(FbOutput::open(&path)?));
                }
                let drm = std::env::var(DRM_VARIABLE).unwrap_or_else(|_| DEFAULT_DRM_DEVICE.to_owned());
                match DrmOutput::open(&drm) {
                    Ok(output) => Ok(Self::Drm(output)),
                    Err(error) if Path::new(DEFAULT_FB_DEVICE).exists() => {
                        log::info!("{drm}: {error}; drawing on {DEFAULT_FB_DEVICE} instead");
                        Ok(Self::Framebuffer(FbOutput::open(DEFAULT_FB_DEVICE)?))
                    }
                    Err(error) => Err(error),
                }
            }
        }
    }

    /// The panel's own size, before any rotation.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Self::Drm(output) => output.size(),
            Self::Framebuffer(output) => output.size(),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Drm(output) => output.describe(),
            Self::Framebuffer(output) => output.describe(),
        }
    }

    /// Copies rows `rows` of an RGBA frame of `app` size onto the panel, turned by `rotation`.
    pub fn present(
        &mut self,
        rgba: &[u8],
        app: (usize, usize),
        rows: Range<usize>,
        rotation: Rotation,
    ) -> Result<(), KmsError> {
        match self {
            Self::Drm(output) => output.present(rgba, app, rows, rotation),
            Self::Framebuffer(output) => {
                blit::copy(&mut output.target(), rgba, app, rows, rotation);
                Ok(())
            }
        }
    }
}
