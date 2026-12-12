//! What lies under each backdrop, drawn again before the frame: the quads before its own, into a texture of the
//! window, then blurred into the texture its quad shows.

use glow::HasContext;

use super::GlSceneRenderer;
use crate::gl::merge::Span;
use crate::gl::plain_state;

impl GlSceneRenderer {
    pub(super) fn draw_backdrops(&self, gl: &glow::Context) {
        let Some(under) = self.backdrops.under() else {
            return;
        };
        let channel = |value: u8| f32::from(value) / 255.0;
        let background = self.background;
        for (index, job) in self.backdrops.jobs().enumerate() {
            plain_state(gl, self.level, under.framebuffer, under.size);
            // SAFETY: the context is current (the module's contract).
            unsafe {
                gl.enable(glow::SCISSOR_TEST);
                under.scissor(gl, &job.read(self.size));
                gl.clear_color(
                    channel(background.r),
                    channel(background.g),
                    channel(background.b),
                    channel(background.a),
                );
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            self.bind(gl);
            let mut selected = None;
            // A frame with backdrops keeps its quads in paint order (no merged draws), so a run is cut at the quad.
            for draw in &self.draws {
                if let Span::Quads(quads) = &draw.span {
                    let cut = quads.start..quads.end.min(job.quad);
                    if !cut.is_empty() {
                        self.draw_quads(gl, (&under, &mut selected), draw.class, &Span::Quads(cut), draw.texture);
                    }
                }
            }
            // SAFETY: as above.
            unsafe { gl.disable(glow::SCISSOR_TEST) };
            self.backdrops.blur(gl, index);
        }
    }

    /// The texture a quad of the media class shows.
    pub(super) fn media_texture(&self, texture: Option<u32>) -> glow::Texture {
        self.backdrops
            .texture(texture)
            .unwrap_or_else(|| self.media.bound(texture))
    }
}
