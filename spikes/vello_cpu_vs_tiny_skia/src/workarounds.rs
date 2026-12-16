//! The cases behind the tiny-skia workarounds of docs/EXTERNAL_DEPS.md (TS-1, 2, 3, 8, 10, 11, 12), run against vello_cpu.
use std::sync::Arc;

use tiny_skia::{
    BlendMode as SkBlend, Color, FillRule, FilterQuality, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke,
    Transform,
};
use vello_cpu::{
    Image, ImageSource, Level, Mask as VMask, Pixmap as VPixmap, RasterizerSettings, RenderContext, RenderSettings,
    Resources, TargetInit,
    color::{
        AlphaColor, Srgb,
        palette::css::{BLUE, RED},
    },
    kurbo::{Affine, BezPath, Circle, Join, Rect as KRect, Shape, Stroke as KStroke},
    peniko::{BlendMode, Compose, ImageQuality, ImageSampler, Mix},
};

type Frame = (u16, u16, Vec<u8>);

fn vello_frame(width: u16, height: u16, init: AlphaColor<Srgb>, draw: impl FnOnce(&mut RenderContext)) -> Frame {
    let mut ctx = RenderContext::new_with(
        width,
        height,
        RenderSettings {
            level: Level::new(),
            num_threads: 0,
        },
    );
    draw(&mut ctx);
    ctx.flush();
    let mut target = VPixmap::new(width, height);
    let settings = RasterizerSettings {
        target_init: TargetInit::Clear(init),
        ..RasterizerSettings::default()
    };
    ctx.render_with(&mut target, &mut Resources::new(), settings);
    (width, height, target.data_as_u8_slice().to_vec())
}

fn skia_frame(width: u16, height: u16, draw: impl FnOnce(&mut Pixmap)) -> Frame {
    let mut pixmap = Pixmap::new(u32::from(width), u32::from(height)).expect("size");
    draw(&mut pixmap);
    (width, height, pixmap.data().to_vec())
}

fn px(frame: &Frame, x: u16, y: u16) -> [u8; 4] {
    let at = (usize::from(y) * usize::from(frame.0) + usize::from(x)) * 4;
    frame.2[at..at + 4].try_into().expect("four bytes")
}

fn paint(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint.force_hq_pipeline = true;
    paint
}

fn rect_path(x: f64, y: f64, w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    path.move_to((x, y));
    path.line_to((x + w, y));
    path.line_to((x + w, y + h));
    path.line_to((x, y + h));
    path.close_path();
    path
}

fn row_ink(frame: &Frame, y: u16) -> f64 {
    (0..frame.0).map(|x| f64::from(px(frame, x, y)[3])).sum::<f64>() / 255.0
}

fn rows_painted(frame: &Frame, x: u16, rows: std::ops::Range<u16>) -> Vec<u16> {
    rows.filter(|y| px(frame, x, *y)[3] != 0).collect()
}

fn ts1_corner() {
    let skia = skia_frame(32, 32, |p| {
        let path = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(10.5, 10.5, 9.0, 9.0).expect("rect"));
        let stroke = Stroke {
            width: 1.0,
            miter_limit: 4.0,
            ..Stroke::default()
        };
        p.stroke_path(&path, &paint(0, 0, 0, 255), &stroke, Transform::identity(), None);
    });
    let vello = vello_frame(32, 32, AlphaColor::TRANSPARENT, |c| {
        c.set_paint(AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255));
        c.set_stroke(KStroke::new(1.0).with_join(Join::Miter));
        c.stroke_path(&rect_path(10.5, 10.5, 9.0, 9.0));
    });
    println!(
        "| TS-1 | corner pixel alpha of a 1 px stroked 10x10 rectangle on whole pixels (255 = full) | {} | {} |",
        px(&skia, 10, 10)[3],
        px(&vello, 10, 10)[3]
    );
}

fn ts8_diagonal() {
    let skia = skia_frame(80, 80, |p| {
        let mut b = PathBuilder::new();
        b.move_to(10.0, 10.0);
        b.line_to(60.0, 60.0);
        let stroke = Stroke {
            width: 1.0,
            ..Stroke::default()
        };
        p.stroke_path(
            &b.finish().expect("line"),
            &paint(0, 0, 0, 255),
            &stroke,
            Transform::identity(),
            None,
        );
    });
    let vello = vello_frame(80, 80, AlphaColor::TRANSPARENT, |c| {
        c.set_paint(AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255));
        c.set_stroke(KStroke::new(1.0));
        let mut line = BezPath::new();
        line.move_to((10.0, 10.0));
        line.line_to((60.0, 60.0));
        c.stroke_path(&line);
    });
    println!(
        "| TS-8 | alpha ink per row of a 1 px line at 45 degrees (ideal 1.41, a vertical line 1.00) | {:.2} | {:.2} |",
        row_ink(&skia, 30),
        row_ink(&vello, 30)
    );
}

fn ts11_round() {
    let skia = skia_frame(32, 20, |p| {
        let mut paint = paint(0, 0, 0, 255);
        paint.anti_alias = false;
        p.fill_rect(
            tiny_skia::Rect::from_xywh(4.0, 2.115, 24.0, 13.77).expect("rect"),
            &paint,
            Transform::identity(),
            None,
        );
    });
    let vello = vello_frame(32, 20, AlphaColor::TRANSPARENT, |c| {
        c.set_aliasing_threshold(Some(128));
        c.set_paint(AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255));
        c.fill_rect(&KRect::new(4.0, 2.115, 28.0, 15.885));
    });
    println!(
        "| TS-11 | rows painted by a non-antialiased rectangle y 2.115..15.885 (centres 2.5..15.5 are inside: rows 2-15) | {:?} | {:?} |",
        rows_painted(&skia, 10, 0..20),
        rows_painted(&vello, 10, 0..20)
    );
}

fn ts2_pipelines() {
    let circle = {
        let mut b = PathBuilder::new();
        b.push_circle(20.3, 20.7, 15.2);
        b.finish().expect("circle")
    };
    let plain_skia = |hq: bool, masked: bool| {
        skia_frame(40, 40, |p| {
            let mut paint = paint(220, 60, 50, 200);
            paint.anti_alias = true;
            paint.force_hq_pipeline = hq;
            let mask = masked.then(|| {
                let mut m = Mask::new(40, 40).expect("size");
                m.fill_path(
                    &PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, 40.0, 40.0).expect("rect")),
                    FillRule::Winding,
                    false,
                    Transform::identity(),
                );
                m
            });
            p.fill_path(&circle, &paint, FillRule::Winding, Transform::identity(), mask.as_ref());
        })
    };
    let d = |a: &Frame, b: &Frame| a.2.iter().zip(&b.2).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    let skia_default = plain_skia(false, false);
    let skia_masked = plain_skia(false, true);
    let vello_draw = |c: &mut RenderContext| {
        c.set_paint(AlphaColor::<Srgb>::from_rgba8(220, 60, 50, 200));
        c.fill_path(&Circle::new((20.3, 20.7), 15.2).to_path(0.05));
    };
    let vello_plain = vello_frame(40, 40, AlphaColor::TRANSPARENT, vello_draw);
    let vello_clip = vello_frame(40, 40, AlphaColor::TRANSPARENT, |c| {
        c.push_clip_path(&rect_path(0.0, 0.0, 40.0, 40.0));
        vello_draw(c);
        c.pop_clip();
    });
    let vello_mask = vello_frame(40, 40, AlphaColor::TRANSPARENT, |c| {
        let mut full = VPixmap::new(40, 40);
        full.data_mut().iter_mut().for_each(|p| p.a = 255);
        c.set_mask(VMask::new_alpha(&full));
        vello_draw(c);
    });
    println!(
        "| TS-2 | max byte difference of the same shape without a clip and under a full clip (no mask / full mask) | {} | {} / {} |",
        d(&skia_default, &skia_masked),
        d(&vello_plain, &vello_clip),
        d(&vello_plain, &vello_mask)
    );
}

fn ts3_unbounded_clip() {
    let skia = skia_frame(40, 40, |p| {
        let mut mask = Mask::new(40, 40).expect("size");
        let clip = tiny_skia::Rect::from_ltrb(0.0, -8.0e37, 40.0, 8.0e37).map(PathBuilder::from_rect);
        if let Some(clip) = clip {
            mask.fill_path(&clip, FillRule::Winding, false, Transform::identity());
        }
        p.fill_rect(
            tiny_skia::Rect::from_xywh(0.0, 0.0, 40.0, 40.0).expect("rect"),
            &paint(255, 0, 0, 255),
            Transform::identity(),
            Some(&mask),
        );
    });
    let vello = vello_frame(40, 40, AlphaColor::TRANSPARENT, |c| {
        c.push_clip_path(&rect_path(0.0, -8.0e37, 40.0, 16.0e37));
        c.set_paint(RED);
        c.fill_rect(&KRect::new(0.0, 0.0, 40.0, 40.0));
        c.pop_clip();
    });
    println!(
        "| TS-3 | opaque pixels (of 1600) after filling under a clip unbounded in y (+-8e37) | {} | {} |",
        opaque(&skia),
        opaque(&vello)
    );
}

fn opaque(frame: &Frame) -> usize {
    frame.2.as_chunks::<4>().0.iter().filter(|p| p[3] == 255).count()
}

fn ts12_source_mask() {
    let skia = skia_frame(8, 8, |p| {
        p.fill(Color::from_rgba8(255, 0, 0, 255));
        let mut left = Mask::new(8, 8).expect("size");
        left.fill_path(
            &PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, 4.0, 8.0).expect("rect")),
            FillRule::Winding,
            false,
            Transform::identity(),
        );
        let mut blue = paint(0, 0, 255, 255);
        blue.blend_mode = SkBlend::Source;
        p.fill_rect(
            tiny_skia::Rect::from_xywh(0.0, 0.0, 8.0, 8.0).expect("rect"),
            &blue,
            Transform::identity(),
            Some(&left),
        );
    });
    let vello = vello_frame(8, 8, AlphaColor::TRANSPARENT, |c| {
        c.set_paint(RED);
        c.fill_rect(&KRect::new(0.0, 0.0, 8.0, 8.0));
        let mut left = VPixmap::new(8, 8);
        for y in 0..8 {
            for x in 0..4 {
                left.data_mut()[y * 8 + x].a = 255;
            }
        }
        c.set_mask(VMask::new_alpha(&left));
        c.set_blend_mode(BlendMode::new(Mix::Normal, Compose::Copy));
        c.set_paint(BLUE);
        c.fill_rect(&KRect::new(0.0, 0.0, 8.0, 8.0));
    });
    println!(
        "| TS-12 | pixels (1, 1) inside and (6, 1) outside the mask after a Source/Copy fill of blue over red | {:?} / {:?} | {:?} / {:?} |",
        px(&skia, 1, 1),
        px(&skia, 6, 1),
        px(&vello, 1, 1),
        px(&vello, 6, 1)
    );
}

fn ts10_turned_edges() {
    let source = |w: u32, h: u32| {
        let mut p = Pixmap::new(w, h).expect("size");
        p.fill(Color::from_rgba8(30, 120, 220, 255));
        p
    };
    let partial = |f: &Frame| {
        f.2.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] != 0 && p[3] != 255)
            .count()
    };
    let skia = skia_frame(80, 80, |p| {
        let src = source(40, 20);
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        p.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &paint,
            Transform::from_rotate_at(30.0, 20.0, 10.0).post_translate(20.0, 25.0),
            None,
        );
    });
    let vello = vello_frame(80, 80, AlphaColor::TRANSPARENT, |c| {
        let mut src = VPixmap::new(40, 20);
        src.data_mut().iter_mut().for_each(|p| {
            *p = vello_cpu::color::PremulRgba8 {
                r: 30,
                g: 120,
                b: 220,
                a: 255,
            }
        });
        src.recompute_may_have_transparency();
        c.set_paint(Image {
            image: ImageSource::Pixmap(Arc::new(src)),
            sampler: ImageSampler {
                quality: ImageQuality::Medium,
                ..ImageSampler::default()
            },
        });
        c.set_transform(Affine::translate((20.0, 25.0)) * Affine::rotate_about(30f64.to_radians(), (20.0, 10.0)));
        c.fill_rect(&KRect::new(0.0, 0.0, 40.0, 20.0));
    });
    println!(
        "| TS-10 | edge pixels with partial alpha of an opaque 40x20 image drawn turned by 30 degrees (jagged = 0) | {} | {} |",
        partial(&skia),
        partial(&vello)
    );
}

fn ts9_blit() {
    use std::time::Instant;
    let (w, h) = (640u16, 400u16);
    let time = |mut f: Box<dyn FnMut()>| {
        for _ in 0..3 {
            f();
        }
        (0..30)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .fold(f64::MAX, f64::min)
    };
    let mut src = Pixmap::new(u32::from(w), u32::from(h)).expect("size");
    src.fill(Color::from_rgba8(30, 120, 220, 255));
    let mut dst = Pixmap::new(u32::from(w), u32::from(h)).expect("size");
    let skia = time(Box::new(move || {
        dst.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Nearest,
                ..PixmapPaint::default()
            },
            Transform::identity(),
            None,
        );
    }));
    let mut v = VPixmap::new(w, h);
    v.data_mut().iter_mut().for_each(|p| {
        *p = vello_cpu::color::PremulRgba8 {
            r: 30,
            g: 120,
            b: 220,
            a: 255,
        }
    });
    v.recompute_may_have_transparency();
    let image = Image {
        image: ImageSource::Pixmap(Arc::new(v)),
        sampler: ImageSampler {
            quality: ImageQuality::Low,
            ..ImageSampler::default()
        },
    };
    let mut ctx = RenderContext::new_with(
        w,
        h,
        RenderSettings {
            level: Level::new(),
            num_threads: 0,
        },
    );
    let mut target = VPixmap::new(w, h);
    let mut resources = Resources::new();
    let vello = time(Box::new(move || {
        ctx.reset();
        ctx.set_paint(image.clone());
        ctx.fill_rect(&KRect::new(0.0, 0.0, f64::from(w), f64::from(h)));
        ctx.flush();
        ctx.render_with(
            &mut target,
            &mut resources,
            RasterizerSettings {
                target_init: TargetInit::Clear(AlphaColor::TRANSPARENT),
                ..RasterizerSettings::default()
            },
        );
    }));
    println!(
        "| TS-9 | ms (min of 30) to draw an opaque 640x400 image at its own size on whole pixels | {skia:.3} | {vello:.3} |"
    );
}

pub fn run() {
    println!("| id | case | tiny-skia 0.12 | vello_cpu 0.5 |");
    println!("|---|---|---|---|");
    ts1_corner();
    ts2_pipelines();
    ts3_unbounded_clip();
    ts8_diagonal();
    ts9_blit();
    ts10_turned_edges();
    ts11_round();
    ts12_source_mask();
}
