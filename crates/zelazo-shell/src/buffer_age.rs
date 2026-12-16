use zelazo_gpu::PixelRect;

/// What to write into a window buffer last shown `age` frames ago so it holds this frame: the frame's damage, and
/// for a buffer two frames old (Wayland and X11 swap two) also the last frame's damage, which it missed. `None` when
/// the whole frame has to be written: a new buffer, an older one, or a last frame written whole.
pub(crate) fn stale_regions(age: u8, damage: &[PixelRect], last: Option<&[PixelRect]>) -> Option<Vec<PixelRect>> {
    match (age, last) {
        (1, _) => Some(damage.to_vec()),
        (2, Some(last)) => {
            let both: Vec<PixelRect> = damage.iter().chain(last).copied().collect();
            let kept = both.iter().enumerate().filter(|&(index, region)| {
                !both.iter().enumerate().any(|(other, cover)| {
                    other != index && covers(cover, region) && (other < index || !covers(region, cover))
                })
            });
            Some(kept.map(|(_, region)| *region).collect())
        }
        _ => None,
    }
}

fn covers(outer: &PixelRect, inner: &PixelRect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.width >= inner.x + inner.width
        && outer.y + outer.height >= inner.y + inner.height
}

#[cfg(test)]
mod tests {
    use zelazo_gpu::PixelRect;

    use super::stale_regions;

    fn rect(x: u32) -> PixelRect {
        PixelRect {
            x,
            y: 0,
            width: 1,
            height: 1,
        }
    }

    #[test]
    fn a_buffer_two_frames_old_also_gets_what_the_last_frame_changed() {
        let (now, last) = ([rect(1)], [rect(2)]);
        assert_eq!(stale_regions(1, &now, Some(&last)), Some(vec![rect(1)]));
        assert_eq!(stale_regions(2, &now, Some(&last)), Some(vec![rect(1), rect(2)]));
        assert_eq!(stale_regions(2, &now, None), None, "the last frame was written whole");
        let wide = PixelRect { width: 5, ..rect(0) };
        assert_eq!(
            stale_regions(2, &[wide], Some(&[rect(1), wide])),
            Some(vec![wide]),
            "each pixel once"
        );
        assert_eq!(stale_regions(0, &now, Some(&last)), None, "a new buffer");
        assert_eq!(stale_regions(3, &now, Some(&last)), None);
    }
}
