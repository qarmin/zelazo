//! One scene program per class of quads. A single program with a branch per kind runs every branch on GPUs without
//! real branching, and it takes seconds to compile there. Per pixel even the plain class (distances of rounded boxes,
//! clips, five interpolated vectors) is what a Vivante GC2000 cannot keep up with: a list scrolled at 5 frames a
//! second. Most quads of an interface need none of that: boxes without corners and glyphs on whole pixels, under
//! clips on whole pixels, are fully in or fully out at every pixel, and the fast class draws them as egui draws all
//! it draws, a color times one texel; the same list scrolls at 30.

use std::ops::Range;

use glow::HasContext;

use super::{GlLevel, program::link};
use crate::{
    error::GpuError,
    scene::{
        batch::Batch,
        instances::{
            Instance, KIND_FILL, KIND_GLYPH, KIND_GRADIENT, KIND_MEDIA, KIND_PICTURE, KIND_SEGMENT, KIND_SHADOW,
            KIND_STROKE, KIND_TRIANGLE, kept::Changed,
        },
    },
};

const VERTEX: &str = include_str!("scene.vert");
const FRAGMENT: &str = include_str!("scene.frag");
const FAST_VERTEX: &str = include_str!("fast.vert");
const FAST_FRAGMENT: &str = include_str!("fast.frag");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    Fast,
    Plain,
    Shadow,
    Media,
    Segment,
    Triangle,
    Picture,
    Gradient,
}

impl Class {
    /// The kind is a whole number the quad was made with, so it is compared as it is: rounding is a library call
    /// on a CPU without a rounding instruction (`ARMv7`), and every quad of every frame is classified.
    pub fn of(quad: &Instance) -> Self {
        let kind = quad.params[2];
        if is_fast(quad, kind) {
            Self::Fast
        } else if kind >= KIND_GRADIENT {
            Self::Gradient
        } else if kind == KIND_SHADOW {
            Self::Shadow
        } else if kind == KIND_MEDIA {
            Self::Media
        } else if kind == KIND_SEGMENT {
            Self::Segment
        } else if kind == KIND_TRIANGLE {
            Self::Triangle
        } else if kind == KIND_PICTURE {
            Self::Picture
        } else {
            debug_assert!(
                kind <= KIND_STROKE || kind == KIND_GLYPH,
                "a kind of quad without a class: {kind}"
            );
            Self::Plain
        }
    }

    const fn define(self) -> &'static str {
        match self {
            Self::Fast => "CLASS_FAST",
            Self::Plain => "CLASS_PLAIN",
            Self::Shadow => "CLASS_SHADOW",
            Self::Media => "CLASS_MEDIA",
            Self::Segment => "CLASS_SEGMENT",
            Self::Triangle => "CLASS_TRIANGLE",
            Self::Picture => "CLASS_PICTURE",
            Self::Gradient => "CLASS_GRADIENT",
        }
    }
}

/// `fract() == 0.0` without the library call `fract` is on `ARMv7`: from 2^23 on every finite `f32` is whole.
#[expect(clippy::float_cmp, reason = "whole means exactly whole")]
fn whole(values: &[f32]) -> bool {
    values.iter().all(|&value| {
        if value.abs() < 8_388_608.0 {
            value == (value as i32) as f32
        } else {
            value.is_finite()
        }
    })
}

/// Whether every pixel of the quad is either fully covered or not at all, so that the fast program gives the pixels
/// of the plain one: a box without corners whose quad is the box on whole pixels, or a glyph on whole pixels, cut by
/// a clip that is on whole pixels or holds the whole quad.
#[expect(clippy::float_cmp, reason = "a box is fast only when its quad is exactly the box")]
fn is_fast(quad: &Instance, kind: f32) -> bool {
    let [x, y, width, height] = quad.bounds;
    let [left, top, right, bottom] = quad.clip;
    let inside = left <= x && top <= y && x + width <= right && y + height <= bottom;
    let clip = (inside || whole(&quad.clip)) && quad.clip_radii.iter().all(|&radius| radius <= 0.0);
    let shape = if kind == KIND_FILL {
        quad.radii.iter().all(|&radius| radius <= 0.0) && quad.shape == quad.bounds
    } else {
        kind == KIND_GLYPH
    };
    shape && clip && whole(&quad.bounds)
}

/// Quads of one class, and of the media class one image texture: one draw call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Run {
    pub quads: Range<u32>,
    pub texture: Option<u32>,
    pub class: Class,
}

/// The classes the runs have, each once.
pub(super) fn classes(runs: &[Run]) -> Vec<Class> {
    let mut classes: Vec<Class> = Vec::new();
    for run in runs {
        if !classes.contains(&run.class) {
            classes.push(run.class);
        }
    }
    classes
}

/// The class of every quad, kept between frames: only the quads a frame changed are classified again.
#[derive(Default)]
pub(super) struct KeptClasses {
    classes: Vec<Class>,
}

impl KeptClasses {
    /// `changed` covers every quad that differs from the last frame's, as it does for the buffer on the GPU.
    pub fn update(&mut self, changed: &Changed, instances: &[Instance]) {
        self.classes.truncate(instances.len());
        if let Changed::Ranges(ranges) = changed {
            for at in ranges.iter().flat_map(Clone::clone) {
                if let (Some(class), Some(quad)) = (self.classes.get_mut(at as usize), instances.get(at as usize)) {
                    *class = Class::of(quad);
                }
            }
        } else {
            self.classes.clear();
        }
        let known = self.classes.len();
        self.classes
            .extend(instances.get(known..).unwrap_or_default().iter().map(Class::of));
    }

    pub fn as_slice(&self) -> &[Class] {
        &self.classes
    }
}

/// The batches cut where the class of the quads changes; the order of the quads stays.
pub(super) fn runs(batches: &[Batch], classes: &[Class]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for batch in batches {
        for at in batch.quads.clone() {
            let Some(&class) = classes.get(at as usize) else {
                break;
            };
            // Only the media program samples the image texture: the others go along with any.
            let texture = batch.texture.filter(|_| class == Class::Media);
            match runs.last_mut() {
                Some(run) if run.quads.end == at && run.texture == texture && run.class == class => {
                    run.quads.end = at + 1;
                }
                _ => runs.push(Run {
                    quads: at..at + 1,
                    texture,
                    class,
                }),
            }
        }
    }
    runs
}

struct Program {
    program: glow::Program,
    target: Option<glow::UniformLocation>,
}

/// The programs of the classes. Building one costs a weak GPU's driver a few hundred milliseconds, so the classes
/// nearly every frame has are built with the renderer and the others when a frame first has them.
pub(super) struct Programs {
    level: GlLevel,
    built: Vec<(Class, Program)>,
}

impl Programs {
    pub fn new(gl: &glow::Context, level: GlLevel, attributes: &[&str]) -> Result<Self, GpuError> {
        let mut programs = Self {
            level,
            built: Vec::new(),
        };
        programs.ensure(gl, &[Class::Fast, Class::Plain], attributes)?;
        Ok(programs)
    }

    /// Builds the programs of `classes` not built yet.
    pub fn ensure(&mut self, gl: &glow::Context, classes: &[Class], attributes: &[&str]) -> Result<(), GpuError> {
        for &class in classes {
            if !self.built.iter().any(|(built, _)| *built == class) {
                self.build(gl, class, attributes)?;
            }
        }
        Ok(())
    }

    fn build(&mut self, gl: &glow::Context, class: Class, attributes: &[&str]) -> Result<(), GpuError> {
        let level = self.level;
        let label = format!("scene ({})", class.define());
        let program = if class == Class::Fast {
            link(gl, level, &label, (FAST_VERTEX, FAST_FRAGMENT), attributes)?
        } else {
            let fragment = format!("#define {}\n{FRAGMENT}", class.define());
            link(gl, level, &label, (VERTEX, &fragment), attributes)?
        };
        // SAFETY: the context is current (the module's contract) and made `program`.
        let target = unsafe {
            gl.use_program(Some(program));
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_atlas").as_ref(), 0);
            gl.uniform_1_i32(gl.get_uniform_location(program, "u_media").as_ref(), 1);
            gl.get_uniform_location(program, "u_target")
        };
        self.built.push((class, Program { program, target }));
        Ok(())
    }

    /// Makes the program of `class` current with the target's numbers; false when it was never built.
    pub fn select(&self, gl: &glow::Context, class: Class, target: [f32; 4]) -> bool {
        let Some((_, program)) = self.built.iter().find(|(built, _)| *built == class) else {
            return false;
        };
        // SAFETY: the context is current (the module's contract) and made the program.
        unsafe {
            gl.use_program(Some(program.program));
            gl.uniform_4_f32(program.target.as_ref(), target[0], target[1], target[2], target[3]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIP: [f32; 4] = [0.0, 0.0, 100.0, 100.0];

    fn quad(bounds: [f32; 4], clip: [f32; 4], params: [f32; 4]) -> Instance {
        Instance {
            bounds,
            shape: if params[2] == KIND_GLYPH {
                [7.0, 9.0, 0.0, 0.0]
            } else {
                bounds
            },
            clip,
            color: [1.0; 4],
            params,
            radii: [0.0; 4],
            clip_radii: [0.0; 4],
        }
    }

    fn kind(kind: f32) -> Instance {
        quad([10.0, 10.0, 20.0, 20.0], CLIP, [0.0, 0.0, kind, 0.0])
    }

    #[test]
    fn only_quads_whose_pixels_are_all_in_or_all_out_are_fast() {
        let box_at = |bounds, clip, radius| {
            Class::of(&Instance {
                radii: [radius, 0.0, 0.0, 0.0],
                ..quad(bounds, clip, [0.0, 0.0, KIND_FILL, 0.0])
            })
        };
        let glyph_at = |bounds, clip| Class::of(&quad(bounds, clip, [0.0, 0.0, KIND_GLYPH, 0.0]));
        assert_eq!(box_at([10.0, 10.0, 20.0, 20.0], CLIP, 0.0), Class::Fast);
        assert_eq!(
            box_at([10.0, 10.0, 20.0, 20.0], CLIP, 4.0),
            Class::Plain,
            "round corners"
        );
        assert_eq!(
            box_at([10.5, 10.0, 20.0, 20.0], CLIP, 0.0),
            Class::Plain,
            "an edge through pixels"
        );
        assert_eq!(
            glyph_at([10.0, 10.0, 6.0, 9.0], [0.0, 12.5, 100.0, 100.0]),
            Class::Plain,
            "cut through pixels"
        );
        assert_eq!(
            glyph_at([10.0, 14.0, 6.0, 9.0], [0.0, 12.5, 100.0, 100.0]),
            Class::Fast,
            "inside the clip"
        );
        assert_eq!(
            glyph_at([10.0, 10.0, 6.0, 9.0], [0.0, 12.0, 100.0, 100.0]),
            Class::Fast,
            "cut on a pixel edge"
        );
        assert_eq!(Class::of(&kind(KIND_STROKE)), Class::Plain);
    }

    #[test]
    fn a_batch_is_cut_where_the_class_changes_and_keeps_its_order() {
        let instances = [
            kind(KIND_FILL),
            kind(KIND_GLYPH),
            kind(KIND_STROKE),
            kind(KIND_SHADOW),
            kind(KIND_FILL),
            kind(KIND_GRADIENT + 70_000.0),
        ];
        let batches = [
            Batch {
                quads: 0..4,
                texture: None,
            },
            Batch {
                quads: 4..6,
                texture: Some(2),
            },
        ];
        let classes: Vec<Class> = instances.iter().map(Class::of).collect();
        let found: Vec<(Range<u32>, Class)> = runs(&batches, &classes)
            .into_iter()
            .map(|run| (run.quads, run.class))
            .collect();
        assert_eq!(
            found,
            [
                (0..2, Class::Fast),
                (2..3, Class::Plain),
                (3..4, Class::Shadow),
                (4..5, Class::Fast),
                (5..6, Class::Gradient)
            ]
        );
    }

    #[test]
    fn kept_classes_follow_the_changed_quads_and_the_length() {
        let mut quads = vec![kind(KIND_FILL), kind(KIND_STROKE), kind(KIND_SHADOW)];
        let mut kept = KeptClasses::default();
        kept.update(&Changed::All, &quads);
        quads[1] = kind(KIND_GLYPH);
        quads.push(kind(KIND_MEDIA));
        kept.update(&Changed::Ranges(vec![1..2, 3..4]), &quads);
        let fresh: Vec<Class> = quads.iter().map(Class::of).collect();
        assert_eq!(kept.as_slice(), fresh);
        quads.truncate(2);
        kept.update(&Changed::Ranges(Vec::new()), &quads);
        assert_eq!(kept.as_slice(), [Class::Fast, Class::Fast]);
    }

    #[test]
    fn whole_is_fract_zero() {
        for value in [
            0.0,
            -0.0,
            1.0,
            -3.0,
            0.5,
            -0.5,
            8_388_607.5,
            8_388_608.0,
            1e30,
            f32::INFINITY,
            f32::NAN,
        ] {
            assert_eq!(whole(&[value]), value.fract() == 0.0, "{value}");
        }
    }
}
