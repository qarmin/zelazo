//! Quads on OpenGL ES 2.0, which cannot draw instances: each quad is four vertices that carry its corner and the
//! quad itself, and every draw call lists their six corners through an index buffer of 16 bit indices.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glow::HasContext;

use super::program::{CORNER, QUAD_ATTRIBUTES};
use crate::error::GpuError;
use crate::scene::instances::Instance;

/// The corners of a quad in the unit square, as its vertices lie in the buffer.
const CORNERS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
/// The two triangles of a quad as places among its vertices: the triangles of `program::CORNERS`, so the same pixels.
const TRIANGLES: [u16; 6] = [0, 1, 2, 2, 1, 3];
/// The quads a 16 bit index reaches from the first vertex the attributes point at.
const REACHED: u32 = (u16::MAX as u32 + 1) / CORNERS.len() as u32;

/// A quad's corner with the quad itself.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Vertex {
    corner: [f32; 2],
    quad: Instance,
}

pub(super) const VERTEX_BYTES: usize = size_of::<Vertex>();
/// The bytes a quad takes in the buffer.
pub(super) const QUAD_BYTES: usize = CORNERS.len() * VERTEX_BYTES;

/// The vertices of `quads`, appended to `vertices`.
pub(super) fn expand(quads: &[Instance], vertices: &mut Vec<Vertex>) {
    vertices.extend(
        quads
            .iter()
            .flat_map(|&quad| CORNERS.map(|corner| Vertex { corner, quad })),
    );
}

/// The indices of the six corners of each quad, the quads counted from the first vertex pointed at.
fn indices(quads: impl Iterator<Item = u32>) -> Vec<u16> {
    quads
        .flat_map(|quad| {
            let first = u16::try_from(quad * CORNERS.len() as u32).unwrap_or(u16::MAX - 3);
            TRIANGLES.map(|corner| first + corner)
        })
        .collect()
}

/// The places of the quads in the buffer, as `Range` of whole quads, in pieces each index can reach.
fn pieces(quads: Range<u32>) -> impl Iterator<Item = Range<u32>> {
    (quads.start..quads.end)
        .step_by(REACHED as usize)
        .map(move |start| start..(start + REACHED).min(quads.end))
}

/// The index buffers: one listing every quad in order, for quads drawn as they lie, and one listing them in the
/// order merged draw calls take them.
pub(super) struct Indices {
    in_order: glow::Buffer,
    listed: glow::Buffer,
    sent: Vec<u32>,
}

impl Indices {
    /// The quads of a frame whose order can be listed: the background quad comes after them.
    pub const MAX_QUADS: usize = REACHED as usize - 1;

    pub fn new(gl: &glow::Context) -> Result<Self, GpuError> {
        let in_order: Vec<u16> = indices(0..REACHED);
        // SAFETY: the context is current (the module's contract); the buffers are made here.
        unsafe {
            let buffer = gl.create_buffer().map_err(GpuError::Gl)?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(buffer));
            let bytes: &[u8] = bytemuck::cast_slice(&in_order);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
            Ok(Self {
                in_order: buffer,
                listed: gl.create_buffer().map_err(GpuError::Gl)?,
                sent: Vec::new(),
            })
        }
    }

    /// Puts `order` in the buffer of listed quads; returns the bytes sent, none when it already held that order.
    pub fn list(&mut self, gl: &glow::Context, order: &[u32]) -> usize {
        if self.sent == order {
            return 0;
        }
        let indices = indices(order.iter().copied());
        let bytes: &[u8] = bytemuck::cast_slice(&indices);
        // SAFETY: the context is current and made the buffer (the module's contract).
        unsafe {
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.listed));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
        }
        self.sent = order.to_vec();
        bytes.len()
    }

    /// Draws the quads at `quads` of the buffer.
    ///
    /// # Safety
    /// The context is current, the buffer of the quads is bound with the attributes pointing at its start, and it
    /// holds the quads.
    pub unsafe fn draw_in_order(&self, gl: &glow::Context, quads: Range<u32>) {
        // SAFETY: the caller's contract.
        unsafe {
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.in_order));
            if quads.end <= REACHED {
                draw(gl, quads.len(), quads.start);
                return;
            }
            // Indices reach only so far: the attributes move to each piece and back after the last.
            for piece in pieces(quads) {
                point_at(gl, piece.start);
                draw(gl, piece.len(), 0);
            }
            point_at(gl, 0);
        }
    }

    /// Draws the quads listed at `listed` of the order `list` sent.
    ///
    /// # Safety
    /// As for `draw_in_order`, and `list` sent an order of quads the buffer holds.
    pub unsafe fn draw_listed(&self, gl: &glow::Context, listed: Range<u32>) {
        // SAFETY: the caller's contract.
        unsafe {
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.listed));
            draw(gl, listed.len(), listed.start);
        }
    }
}

/// Draws `quads` quads whose indices start at the `first`th quad's in the bound index buffer.
///
/// # Safety
/// The context is current, the buffers bound and the indices within them.
unsafe fn draw(gl: &glow::Context, quads: usize, first: u32) {
    let corners = TRIANGLES.len();
    let count = i32::try_from(quads * corners).unwrap_or(i32::MAX);
    let offset = i32::try_from(first as usize * corners * size_of::<u16>()).unwrap_or(i32::MAX);
    // SAFETY: the caller's contract.
    unsafe { gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_SHORT, offset) };
}

/// Points the corner and the attributes of a quad at the vertices of the `first` quad of the bound buffer.
///
/// # Safety
/// The context is current and the buffer of the quads bound.
pub(super) unsafe fn point_at(gl: &glow::Context, first: u32) {
    let (stride, start) = (VERTEX_BYTES as i32, first as i32 * QUAD_BYTES as i32);
    // SAFETY: the caller's contract.
    unsafe {
        gl.vertex_attrib_pointer_f32(CORNER, 2, glow::FLOAT, false, stride, start);
        for attribute in 1..=QUAD_ATTRIBUTES {
            let at = start + 8 + (attribute as i32 - 1) * 16;
            gl.vertex_attrib_pointer_f32(attribute, 4, glow::FLOAT, false, stride, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quad_is_two_triangles_of_its_four_vertices() {
        assert_eq!(indices([0, 2].into_iter()), [0, 1, 2, 2, 1, 3, 8, 9, 10, 10, 9, 11]);
        let last = indices(std::iter::once(REACHED - 1));
        assert_eq!(last.iter().max(), Some(&u16::MAX));
    }

    #[test]
    fn quads_beyond_what_an_index_reaches_are_drawn_in_pieces() {
        assert_eq!(pieces(3..10).collect::<Vec<_>>(), vec![3..10]);
        let far = REACHED * 2 + 5;
        assert_eq!(
            pieces(1..far).collect::<Vec<_>>(),
            [1..REACHED + 1, REACHED + 1..REACHED * 2 + 1, REACHED * 2 + 1..far]
        );
    }
}
