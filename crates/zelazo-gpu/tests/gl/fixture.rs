use zelazo_gpu::{
    SceneFrameStats,
    gl::{GlFramePresenter, GlHeadless, GlLevel, GlSceneRenderer, GlTarget},
};
use zelazo_ir::{LineCap, NodeKey};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Comparison, CpuRenderer, Frame, compare};
use zelazo_scene::{Assets, Command, DisplayList, Op, Part, Rgba8Image, polyline_bounds};
use zelazo_text::SharedText;
use zelazo_theme::Color;
use zelazo_video::VideoFrame;

pub(crate) const SIZE: (u32, u32) = (240, 160);
pub(crate) const BACKGROUND: Color = Color::rgb(24, 26, 32);

pub(crate) struct Bench {
    pub(crate) context: GlHeadless,
    frame: GlFramePresenter,
    pub(crate) renderer: GlSceneRenderer,
    reference: CpuRenderer,
    /// What both renderers shape with.
    pub(crate) text: SharedText,
}

/// A context of every level, each with an offscreen buffer for a window; none where there is no EGL device.
/// The levels to test: all of them, or the one `ZELAZO_GL_API` names; none where there is no EGL device.
pub(crate) fn levels() -> Vec<GlLevel> {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return Vec::new();
    }
    let only = std::env::var("ZELAZO_GL_API")
        .ok()
        .and_then(|name| GlLevel::named(&name));
    only.map_or_else(|| GlLevel::ALL.to_vec(), |level| vec![level])
}

pub(crate) fn context(level: GlLevel) -> GlHeadless {
    GlHeadless::with_window(level, SIZE).expect("an EGL device, or ZELAZO_NO_GPU=1 where there is none")
}

/// A renderer of every level. Only the last context made is current, so each bench is used up before the next.
pub(crate) fn benches() -> impl Iterator<Item = Bench> {
    levels().into_iter().map(|level| {
        let context = context(level);
        let (gl, text) = (context.gl(), SharedText::new());
        Bench {
            frame: GlFramePresenter::new(gl, level).expect("the frame program"),
            renderer: GlSceneRenderer::new(gl, level, text.clone()).expect("the scene program"),
            reference: CpuRenderer::new(text.clone()),
            text,
            context,
        }
    })
}

impl Bench {
    pub(crate) fn level(&self) -> GlLevel {
        self.context.level()
    }

    pub(crate) fn canvas(&mut self) -> GlTarget {
        self.frame.canvas(self.context.gl(), SIZE).expect("a frame texture").0
    }

    pub(crate) fn read(&mut self) -> Frame {
        let pixels = self.canvas().read_pixels(self.context.gl()).expect("pixels read back");
        Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame")
    }

    pub(crate) fn draw(&mut self, list: &DisplayList, assets: &dyn Assets) -> (Frame, SceneFrameStats) {
        let canvas = self.canvas();
        let gl = self.context.gl();
        let stats = self.renderer.prepare(gl, list, assets, SIZE, BACKGROUND);
        self.renderer.draw(gl, &canvas);
        (self.read(), stats)
    }

    pub(crate) fn reference(&mut self, list: &DisplayList, assets: &dyn Assets) -> Frame {
        let rendered = self.reference.render(list, SIZE.0, SIZE.1, BACKGROUND, assets);
        rendered.expect("a reference frame").frame
    }

    /// Both renderers on one list: how far the OpenGL frame is from the reference at `tolerance`.
    pub(crate) fn against(
        &mut self,
        list: &DisplayList,
        assets: &dyn Assets,
        tolerance: u8,
    ) -> (Comparison, SceneFrameStats) {
        let (drawn, stats) = self.draw(list, assets);
        let reference = self.reference(list, assets);
        (compare(&reference, &drawn, tolerance).expect("equal sizes"), stats)
    }
}

pub(crate) fn at(key: &str, clip: Option<Rect>, op: Op) -> Command {
    Command::new(NodeKey::new(key), Part::Fill, clip, op)
}

pub(crate) fn fill(key: &str, rect: Rect, radius: f32, color: Color) -> Command {
    at(
        key,
        None,
        Op::Fill {
            rect,
            radii: zelazo_scene::Radii::all(radius),
            color,
        },
    )
}

pub(crate) fn stroke(key: &str, rect: Rect, radii: zelazo_scene::Radii, width: f32) -> Command {
    let color = Color::rgba(255, 255, 255, 200);
    at(
        key,
        None,
        Op::Stroke {
            rect,
            radii,
            width,
            color,
        },
    )
}

pub(crate) fn line(key: &str, points: Vec<[f32; 2]>, width: f32, cap: LineCap, dash: Option<[f32; 2]>) -> Command {
    let op = Op::Polyline {
        rect: polyline_bounds(&points, width),
        points,
        width,
        closed: false,
        breaks: Vec::new(),
        cap,
        dash,
        color: Color::rgb(255, 210, 63),
        turning: None,
    };
    at(key, None, op)
}

pub(crate) fn picture(width: u32, height: u32, seed: u8, translucent: bool) -> Rgba8Image {
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let step = if (x / 4 + y / 4) % 2 == 0 { 90 } else { 0 };
            let alpha = if translucent { 255 - x * 255 / width } else { 255 };
            data.extend([
                (x * 255 / width) as u8,
                (y * 255 / height) as u8 ^ seed,
                step + seed / 2,
                alpha as u8,
            ]);
        }
    }
    Rgba8Image { width, height, data }
}

pub(crate) fn image(rect: Rect, source: &str, clip: Option<Rect>) -> Command {
    let op = Op::Image {
        rect,
        source: source.to_owned(),
        fit: zelazo_ir::MediaFit::Fill,
        tint: Color::white(),
        sampling: zelazo_ir::Sampling::Linear,
    };
    at(source, clip, op)
}

pub(crate) fn planes(width: u32, height: u32, shift: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let y = (0..height)
        .flat_map(|row| (0..width).map(move |column| ((column * 7 + row * 3 + shift) % 220 + 16) as u8))
        .collect();
    let u = (0..ch)
        .flat_map(|_row| (0..cw).map(move |column| ((column * 9 + shift) % 200 + 28) as u8))
        .collect();
    let v = (0..ch)
        .flat_map(|row| (0..cw).map(move |_| ((row * 11 + shift) % 200 + 28) as u8))
        .collect();
    (y, u, v)
}

pub(crate) fn i420(width: u32, height: u32, shift: u32) -> VideoFrame {
    let (mut data, u, v) = planes(width, height, shift);
    data.extend(u);
    data.extend(v);
    VideoFrame::i420(width, height, data).expect("an I420 frame")
}

pub(crate) fn nv12(width: u32, height: u32, shift: u32) -> VideoFrame {
    let (y, u, v) = planes(width, height, shift);
    let uv: Vec<u8> = u.iter().zip(&v).flat_map(|(&u, &v)| [u, v]).collect();
    VideoFrame::nv12(width, height, [y, uv].concat()).expect("an NV12 frame")
}

pub(crate) fn pattern(seed: u8) -> Vec<u8> {
    (0..SIZE.0 * SIZE.1)
        .flat_map(|index| {
            let (x, y) = (index % SIZE.0, index / SIZE.0);
            [
                (x * 4) as u8 ^ seed,
                (y * 6) as u8,
                seed.wrapping_add((x + y) as u8),
                255,
            ]
        })
        .collect()
}
