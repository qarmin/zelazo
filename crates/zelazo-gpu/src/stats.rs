//! What a GPU renderer reports of a frame.

/// Numbers of one prepared frame, for `stats` and the overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneFrameStats {
    /// Commands drawn and commands that could not touch the window.
    pub drawn: usize,
    pub skipped: usize,
    /// Quads sent to the GPU, glyph quads among them.
    pub instances: usize,
    pub glyphs: usize,
    pub instance_bytes: usize,
    pub draw_calls: usize,
    /// Glyph variants rasterized for this frame and held by the atlas now.
    pub glyphs_rasterized: usize,
    pub atlas_glyphs: usize,
    /// The atlas ran full at its largest and was emptied; more than one per frame means the frame alone does not fit.
    pub atlas_resets: usize,
    /// The side of the glyph atlas in pixels now; it grows when a frame does not fit.
    pub atlas_side: u32,
    /// Glyphs not drawn lately let go of to make room for this frame's, before the atlas grows or is emptied.
    pub atlas_evicted: usize,
    /// Image, video and canvas textures held now, and what was written into them for this frame.
    pub textures: usize,
    pub texture_uploads: usize,
    pub texture_bytes: usize,
    /// Video frames drawn straight from a decoder's GPU surface, without a copy through RAM.
    pub imported_frames: usize,
    /// Images, video frames and canvases without pixels, drawn as the placeholder.
    pub missing_media: usize,
}
