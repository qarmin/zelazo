//! Images, video frames and canvases of an application drawn on the GPU against the same frame from the reference.
//! Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, read_pixels, wgpu};
use zelazo_ir::{Code, Dimension, Edges, FlexDirection, LayoutStyle, Size, Style};
use zelazo_protocol::Server;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_scene::{MemoryAssets, Rgba8Image};
use zelazo_shell::Session;
use zelazo_test::{Harness, Raster};
use zelazo_video::{VideoFrame, Videos};

const WINDOW: (u32, u32) = (320, 240);

struct Gallery;

fn sized(element: Element<()>, width: f32, height: f32) -> Element<()> {
    element.layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

impl App for Gallery {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(12.0),
                gap: 8.0,
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.background".into()),
                ..Style::default()
            })
            .child(Element::text("title", "Gallery"))
            .child(sized(Element::image("photo", "photo"), 160.0, 90.0))
            .child(sized(Element::video("camera", "camera"), 120.0, 50.0))
            .child(sized(Element::canvas("plot", "nothing drawn yet"), 60.0, 30.0))
    }
}

fn stripes(width: u32, height: u32, shift: u32) -> Rgba8Image {
    let data = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let band = if ((x + y + shift) / 6).is_multiple_of(2) {
                220
            } else {
                40
            };
            [band, (x * 255 / width) as u8, (y * 255 / height) as u8, 255]
        })
        .collect();
    Rgba8Image { width, height, data }
}

#[test]
fn an_application_with_media_looks_the_same_on_the_gpu_as_in_the_reference() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let target = OffscreenTarget::new(&gpu.device, WINDOW.0, WINDOW.1);
    let assets = MemoryAssets::default()
        .with("photo", stripes(48, 27, 0))
        .with("camera", stripes(240, 100, 3));
    let mut harness = Harness::new(Gallery)
        .size(WINDOW.0, WINDOW.1)
        .assets(assets)
        .allow(Code::MissingAsset);
    let reference = harness.frame().expect("a reference frame").clone();
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, harness.text_engine());
    let (list, background, assets) = harness.paint_input().expect("a display list");
    let stats = renderer.prepare(&gpu.device, &gpu.queue, list, assets, WINDOW, background);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    let drawn = Frame::from_rgba(WINDOW.0, WINDOW.1, pixels).expect("a frame");

    assert_eq!(
        (stats.textures, stats.missing_media, stats.draw_calls),
        (2, 1, 2),
        "{stats:?}"
    );
    let photo = harness.rect("photo").expect("the photo").center();
    let at = (photo.x as u32, photo.y as u32);
    assert_ne!(drawn.pixel(at.0, at.1), Some([255, 0, 255, 255]), "not the placeholder");
    let result = compare(&reference, &drawn, 24).expect("equal sizes");
    assert!(result.percent() < 0.1 && result.max_delta <= 64, "{result:?}");
}

#[test]
fn a_window_that_draws_on_the_gpu_still_reports_what_has_no_pixels() {
    let assets = MemoryAssets::default().with("photo", stripes(48, 27, 0));
    let mut harness = Harness::new(Gallery)
        .size(WINDOW.0, WINDOW.1)
        .assets(assets)
        .allow(Code::MissingAsset);
    harness.set_raster(Raster::OnDemand);
    let missing = |harness: &mut Harness<Gallery>| -> Vec<String> {
        harness
            .diagnostics()
            .unwrap()
            .iter()
            .filter(|diagnostic| diagnostic.code == Code::MissingAsset)
            .map(|diagnostic| diagnostic.message.clone())
            .collect()
    };
    let found = missing(&mut harness);
    assert_eq!(found.len(), 2, "the video and the canvas: {found:?}");
    assert!(found.iter().any(|message| message.contains("camera")), "{found:?}");
    harness.frame().expect("the reference frame, painted on demand");
    assert_eq!(missing(&mut harness), found, "painting does not report them again");
}

#[test]
fn a_session_shows_a_new_video_frame_as_the_damage_of_its_rectangle() {
    let videos = Videos::new();
    let mut harness = Harness::new(Gallery)
        .size(WINDOW.0, WINDOW.1)
        .assets(MemoryAssets::default().with("photo", stripes(48, 27, 0)))
        .videos(videos.clone())
        .allow(Code::MissingAsset);
    harness.set_raster(Raster::OnDemand);
    let mut session = Session::new(Server::new(harness));
    let camera = videos.source("camera");
    let frame = |shift| {
        let image = stripes(240, 100, shift);
        VideoFrame::rgba(image.width, image.height, image.data).expect("a frame")
    };
    camera.push(frame(0));
    session.scene().expect("the first frame");
    session.deliver_tasks();
    session.scene().expect("the frame published before the start");
    assert!(!session.needs_frame());

    camera.push(frame(5));
    session.deliver_tasks();
    assert!(session.needs_frame(), "a new frame of a stream is something to show");
    let rect = session.harness_mut().rect("camera").expect("the video");
    let scene = session.scene().expect("the next frame");
    let damage = scene.damage.expect("regions, not everything");
    assert_eq!(damage.len(), 1);
    let pixels = damage[0];
    assert_eq!(
        (pixels.x, pixels.y, pixels.width, pixels.height),
        (rect.x as u32, rect.y as u32, rect.width as u32, rect.height as u32)
    );
    assert!(!session.needs_frame());
}
