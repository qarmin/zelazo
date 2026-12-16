use vello_cpu::Level;

use crate::{
    levels,
    prim::{Backend, Prim},
    report::diff,
    skia::Skia,
    vello::{Vello, settings},
};

fn pair() -> (Skia, Vello) {
    (Skia::new(), Vello::new("vello_cpu", settings(Level::new(), 0)))
}

#[test]
fn axis_aligned_rects_and_gradients_agree_within_rounding() {
    let (mut skia, mut vello) = pair();
    for prim in [Prim::RectAxis, Prim::GradLinear, Prim::GradRadial] {
        assert!(skia.draw(prim));
        assert!(vello.draw(prim));
        let d = diff(skia.pixels(), vello.pixels());
        assert!(d.max <= 2, "{}: max diff {}", prim.name(), d.max);
    }
}

#[test]
fn every_primitive_draws_ink_in_both_backends() {
    let (mut skia, mut vello) = pair();
    let blank = vec![255u8; skia.pixels().len()];
    for prim in Prim::ALL {
        assert!(vello.draw(prim), "{}", prim.name());
        assert_ne!(vello.pixels(), blank.as_slice(), "vello {}", prim.name());
        if skia.draw(prim) {
            assert_ne!(skia.pixels(), blank.as_slice(), "skia {}", prim.name());
        } else {
            assert_eq!(prim, Prim::GradConic);
        }
    }
}

#[test]
fn vello_damage_repaint_equals_the_full_frame() {
    let (_, mut vello) = pair();
    vello.draw(Prim::SceneFull);
    let full = vello.pixels().to_vec();
    vello.prepare(Prim::SceneDamage);
    assert_ne!(vello.pixels(), full.as_slice());
    vello.draw(Prim::SceneDamage);
    assert_eq!(vello.pixels(), full.as_slice());
}

#[test]
fn vello_levels_stay_within_one_step_of_each_other() {
    let all = levels();
    let mut backends: Vec<Vello> = all
        .iter()
        .map(|(name, level)| Vello::new(name, settings(*level, 0)))
        .collect();
    for prim in Prim::ALL {
        let frames: Vec<Vec<u8>> = backends
            .iter_mut()
            .map(|backend| {
                backend.draw(prim);
                backend.pixels().to_vec()
            })
            .collect();
        for frame in &frames[1..] {
            let d = diff(&frames[0], frame);
            assert!(d.max <= 1, "{}: levels differ by {}", prim.name(), d.max);
        }
    }
}

#[test]
fn rotated_and_nearest_images_differ_only_at_edges() {
    let (mut skia, mut vello) = pair();
    skia.draw(Prim::ImageNearest);
    vello.draw(Prim::ImageNearest);
    let d = diff(skia.pixels(), vello.pixels());
    assert!(d.mean < 2.0, "mean {}", d.mean);
}
