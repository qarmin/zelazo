use serde::{Deserialize, Serialize};

use super::{RegionDto, SelectorDto};

/// Whose pixels a screenshot shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenshotSource {
    /// The frame of the reference CPU renderer: the same on every machine.
    #[default]
    Reference,
    /// The frame the window's renderer drew, read back from the graphics card. Only a window has it.
    Window,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScreenshotParams {
    /// Cut the picture to this node.
    pub target: Option<SelectorDto>,
    /// Cut the picture to this window region; ignored when `target` is given.
    pub region: Option<RegionDto>,
    /// Write the PNG to this file instead of returning it: the answer stays short.
    pub path: Option<String>,
    /// Also write the frame's display list with its pictures to this file, for `just replay`: the whole frame,
    /// whatever part of it the picture is cut to.
    pub scene: Option<String>,
    pub source: ScreenshotSource,
    /// A kept frame (`FramesResult`) by its number in place of the present one, for `scene` too. It has pixels and no
    /// nodes, so it is cut by `region` only.
    pub frame: Option<usize>,
    /// With `source: "window"`: the debug overlay drawn over the picture, as the window shows it with F12, whether
    /// it is shown or not. The distance from the reference is of the window's pixels under it.
    pub overlay: bool,
}

/// How far a picture of the window is from the same part of the reference frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceDiffDto {
    /// Pixels with any channel different.
    pub differing_pixels: u64,
    /// Pixels with a channel further than 24 levels away: what a person sees.
    pub visible_pixels: u64,
    /// The largest difference of one channel, 0 to 255.
    pub max_delta: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenshotResult {
    pub width: u32,
    pub height: u32,
    pub mime: String,
    /// The PNG; empty when it was written to `path`.
    pub data_base64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Only with `source: "window"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<ReferenceDiffDto>,
}
