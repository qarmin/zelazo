//! The runs of quads that share an image texture: a draw call each.

use std::ops::Range;

use super::instances::Quads;

/// A run of quads drawn with one image texture bound; quads that show no image go along with any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Batch {
    pub quads: Range<u32>,
    pub texture: Option<u32>,
}

pub(crate) fn batches(quads: &Quads) -> Vec<Batch> {
    let total = u32::try_from(quads.instances.len()).unwrap_or(u32::MAX);
    let (mut out, mut start, mut current) = (Vec::new(), 0, None);
    for &(index, texture) in &quads.textured {
        if current.is_some_and(|bound| bound != texture) {
            out.push(Batch {
                quads: start..index,
                texture: current,
            });
            start = index;
        }
        current = Some(texture);
    }
    if total > start {
        out.push(Batch {
            quads: start..total,
            texture: current,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(instances: usize, textured: &[(u32, u32)]) -> Vec<(Range<u32>, Option<u32>)> {
        let quads = Quads {
            instances: vec![bytemuck::Zeroable::zeroed(); instances],
            textured: textured.to_vec(),
        };
        batches(&quads)
            .into_iter()
            .map(|batch| (batch.quads, batch.texture))
            .collect()
    }

    #[test]
    fn a_new_draw_call_starts_only_where_the_image_texture_changes() {
        assert_eq!(ranges(0, &[]), []);
        assert_eq!(ranges(5, &[]), [(0..5, None)]);
        assert_eq!(
            ranges(5, &[(3, 7)]),
            [(0..5, Some(7))],
            "one image goes with everything"
        );
        assert_eq!(ranges(6, &[(1, 7), (4, 7)]), [(0..6, Some(7))], "the same image twice");
        assert_eq!(
            ranges(6, &[(1, 7), (2, 8), (5, 7)]),
            [(0..2, Some(7)), (2..5, Some(8)), (5..6, Some(7))]
        );
    }
}
