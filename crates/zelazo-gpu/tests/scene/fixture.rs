use zelazo_gpu::{Gpu, OffscreenTarget, SceneFrameStats, SceneRenderer, read_pixels, wgpu};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Comparison, CpuRenderer, Frame, compare};
use zelazo_scene::{Command, DisplayList, MemoryAssets, Op, Part};
use zelazo_text::SharedText;
use zelazo_theme::{Color, Theme, Typography};

pub(crate) const SIZE: (u32, u32) = (240, 160);
pub(crate) const BACKGROUND: Color = Color::rgb(24, 26, 32);

pub(crate) struct Bench {
    pub(crate) gpu: &'static Gpu,
    pub(crate) target: OffscreenTarget,
    pub(crate) renderer: SceneRenderer,
    pub(crate) reference: CpuRenderer,
    pub(crate) assets: MemoryAssets,
    /// What both renderers shape with.
    pub(crate) text: SharedText,
}

pub(crate) fn bench() -> Option<Bench> {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return None;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let text = SharedText::new();
    Some(Bench {
        target: OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1),
        renderer: SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text.clone()),
        reference: CpuRenderer::new(text.clone()),
        assets: MemoryAssets::default(),
        text,
        gpu,
    })
}

impl Bench {
    pub(crate) fn draw(&mut self, list: &DisplayList) -> (Frame, SceneFrameStats) {
        let stats = self
            .renderer
            .prepare(&self.gpu.device, &self.gpu.queue, list, &self.assets, SIZE, BACKGROUND);
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.renderer.draw(&mut encoder, &self.target.view);
        self.gpu.queue.submit([encoder.finish()]);
        let pixels = read_pixels(&self.gpu.device, &self.gpu.queue, &self.target).expect("pixels read back");
        (Frame::from_rgba(SIZE.0, SIZE.1, pixels).expect("a frame"), stats)
    }

    /// Both renderers on one list: how far the GPU frame is from the reference at `tolerance`.
    pub(crate) fn against_reference(&mut self, list: &DisplayList, tolerance: u8) -> (Comparison, SceneFrameStats) {
        let (drawn, stats) = self.draw(list);
        let reference = self
            .reference
            .render(list, SIZE.0, SIZE.1, BACKGROUND, &self.assets)
            .expect("a reference frame");
        assert!(reference.diagnostics.is_empty(), "{:?}", reference.diagnostics);
        (
            compare(&reference.frame, &drawn, tolerance).expect("equal sizes"),
            stats,
        )
    }
}

pub(crate) fn list(commands: impl IntoIterator<Item = (Option<Rect>, Op)>) -> DisplayList {
    commands
        .into_iter()
        .enumerate()
        .map(|(index, (clip, op))| Command::new(NodeKey::new(format!("n{index}")), Part::Fill, clip, op))
        .collect()
}

pub(crate) fn body() -> Typography {
    Theme::dark().typography(&"type.body".into()).expect("the body style")
}
