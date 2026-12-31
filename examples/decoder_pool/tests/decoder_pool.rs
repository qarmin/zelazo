//! The application's decoder plugged into zelazo: frames shown from its own buffers and textures, which come back
//! to its pools, and drawn by wgpu as the CPU reference draws them.

use std::time::{Duration, Instant};

use zelazo_example_decoder_pool::{
    MAX_STREAMS, Msg, Player,
    decoder::{ROW_ALIGN, SyntheticDecoder, layout},
    streams::{Streams, source},
};
use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, WgpuDevice, read_pixels, wgpu};
use zelazo_raster_cpu::{Frame, compare};
use zelazo_test::{FrameMemory, Harness};
use zelazo_video::{PixelFormat, Showing, Videos};

const WINDOW: (u32, u32) = (640, 400);
const PICTURE: (u32, u32) = (150, 84);

#[test]
fn frames_are_shown_from_the_pool_buffers_with_padded_rows_and_go_back_to_the_pool() {
    let mut decoder = SyntheticDecoder::new(0, PICTURE);
    let videos = Videos::new();
    let mut harness = Harness::new(Player::new(1, PICTURE))
        .size(WINDOW.0, WINDOW.1)
        .videos(videos.clone());
    for _ in 0..20 {
        let frame = decoder.decode().unwrap();
        let luma = frame.plane(0).unwrap();
        assert_eq!(luma.stride(), PICTURE.0.next_multiple_of(ROW_ALIGN as u32) as usize);
        assert_eq!(
            luma.data().as_ptr(),
            frame.buffer().unwrap().bytes().as_ptr(),
            "the decoder's own bytes, not a copy"
        );
        assert_eq!(frame.format(), PixelFormat::Nv12);
        videos.publish(&source(0), frame);
        harness.frame().unwrap();
    }
    assert_eq!(decoder.buffers.taken(), 20);
    assert!(
        decoder.buffers.made() <= 2,
        "the shown frame and the next one: {} buffers",
        decoder.buffers.made()
    );
    let (planes, len) = layout(PICTURE);
    assert!(planes[1].offset > planes[0].stride * PICTURE.1 as usize && len > planes[1].offset);
}

/// Every stream drawn by wgpu and by the CPU renderer, with the frames the GPU imported.
fn drawn_on_both(on_gpu: bool) -> (Frame, Frame, usize) {
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    let device = gpu
        .render_device()
        .native::<WgpuDevice>()
        .cloned()
        .expect("a wgpu device");
    let videos = Videos::new();
    for index in 0..MAX_STREAMS {
        let mut decoder = SyntheticDecoder::new(index, PICTURE);
        let frame = if on_gpu {
            decoder.decode_on(&device)
        } else {
            decoder.decode()
        };
        videos.publish(&source(index), frame.expect("a decoded frame"));
    }
    let mut harness = Harness::new(Player::new(MAX_STREAMS, PICTURE))
        .size(WINDOW.0, WINDOW.1)
        .videos(videos);
    let reference = harness.frame().expect("a reference frame").clone();
    let text = harness.text_engine();
    let (list, background, assets) = harness.paint_input().expect("a display list");
    let target = OffscreenTarget::new(&gpu.device, WINDOW.0, WINDOW.1);
    let mut renderer = SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text);
    let stats = renderer.prepare(&gpu.device, &gpu.queue, list, assets, WINDOW, background);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    renderer.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    let pixels = read_pixels(&gpu.device, &gpu.queue, &target).expect("pixels read back");
    (
        reference,
        Frame::from_rgba(WINDOW.0, WINDOW.1, pixels).expect("a frame"),
        stats.imported_frames,
    )
}

#[test]
fn streams_from_ram_and_from_the_decoders_textures_are_drawn_on_the_gpu_as_on_the_cpu() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    for on_gpu in [false, true] {
        let (reference, drawn, imported) = drawn_on_both(on_gpu);
        let (edges, close) = (
            compare(&reference, &drawn, 24).unwrap(),
            compare(&reference, &drawn, 4).unwrap(),
        );
        assert!(
            close.max_delta <= 64 && edges.percent() <= 0.1 && close.percent() <= 1.0,
            "on_gpu {on_gpu}: {edges:?} {close:?}"
        );
        assert_eq!(imported, if on_gpu { MAX_STREAMS } else { 0 }, "on_gpu {on_gpu}");
    }
}

#[test]
fn stats_tell_each_stream_its_frames_and_where_the_shown_one_lies() {
    let videos = Videos::new();
    let waiting = videos.source(&source(1));
    let mut decoder = SyntheticDecoder::new(0, PICTURE);
    for _ in 0..3 {
        videos.publish(&source(0), decoder.decode().unwrap());
    }
    let mut harness = Harness::new(Player::new(2, PICTURE))
        .size(WINDOW.0, WINDOW.1)
        .videos(videos.clone());
    let stats = harness.stats().unwrap();
    let stream = &stats.videos[&source(0)];
    assert_eq!(
        (stream.published, stream.replaced_unseen, stream.last_sequence),
        (3, 2, 3)
    );
    let frame = stream.frame.as_ref().unwrap();
    assert_eq!(
        (frame.width, frame.height, frame.format, frame.memory),
        (PICTURE.0, PICTURE.1, PixelFormat::Nv12, FrameMemory::Ram)
    );
    assert!(
        !stats.videos.contains_key(waiting.name()),
        "nothing published there yet"
    );
    assert_eq!(stats.video_device, None, "no window told the streams its device");
    let json = harness.stats_json().unwrap();
    assert!(
        json.contains("\"memory\": \"ram\"") && json.contains("\"format\": \"nv12\""),
        "{json}"
    );
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().unwrap();
    videos.set_render_device(Some(gpu.render_device()));
    let device = gpu.render_device().native::<WgpuDevice>().cloned().unwrap();
    videos.publish(&source(0), decoder.decode_on(&device).unwrap());
    let stats = harness.stats().unwrap();
    let frame = stats.videos[&source(0)].frame.as_ref().unwrap();
    assert_eq!(frame.memory, FrameMemory::RendererTextures);
    assert!(stats.video_device.unwrap().renderer_textures);
}

/// Waits for the decoders instead of a fixed time: a busy machine decodes fewer pictures in it.
fn reaches(published: &dyn Fn() -> u64, target: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if published() >= target {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn decoders_stop_while_their_stream_is_hidden_and_start_again_when_it_is_shown() {
    let videos = Videos::new();
    let streams = Streams::start(&videos, MAX_STREAMS, PICTURE, 200.0, (true, false));
    let mut harness = Harness::new(Player::new(1, PICTURE))
        .size(WINDOW.0, WINDOW.1)
        .videos(videos.clone());
    harness.frame().unwrap();
    assert!(videos.showing(&source(0)).wanted() && !videos.showing(&source(3)).wanted());
    std::thread::sleep(Duration::from_millis(50));
    let published = |index| videos.stats().get(&source(index)).map_or(0, |stream| stream.published);
    let (shown_before, hidden_before) = (published(0), published(3));
    assert!(
        reaches(&|| published(0), shown_before + 10),
        "{} -> {}",
        shown_before,
        published(0)
    );
    assert_eq!(published(3), hidden_before, "nothing decoded for a hidden tile");

    harness.send(Msg::Show(4));
    harness.frame().unwrap();
    let Showing::Visible { width, height } = videos.showing(&source(3)) else {
        panic!("stream 3 is shown now: {:?}", videos.showing(&source(3)));
    };
    assert!(width > 100 && height > 100, "{width}x{height}");
    assert!(
        reaches(&|| published(3), hidden_before + 10),
        "{} -> {}",
        hidden_before,
        published(3)
    );
    let stats = harness.stats().unwrap();
    assert_eq!(stats.videos[&source(3)].showing, videos.showing(&source(3)));
    drop(streams);
}

#[test]
fn a_stream_shown_smaller_than_its_pictures_is_decoded_at_the_size_it_is_drawn_at() {
    let videos = Videos::new();
    let streams = Streams::start(&videos, 1, (1280, 720), 200.0, (true, false));
    let mut harness = Harness::new(Player::new(1, (1280, 720)))
        .size(WINDOW.0, WINDOW.1)
        .videos(videos.clone());
    harness.frame().unwrap();
    let Showing::Visible { width, height } = videos.showing(&source(0)) else {
        panic!("shown: {:?}", videos.showing(&source(0)));
    };
    assert!(width < 1280 && height < 720, "{width}x{height}");
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    // The size told is the box or, once a frame came, the picture in it: as high, less wide.
    let expected = ((height * 1280).div_ceil(720), height);
    assert!(harness.rect("tile-0").unwrap().width > expected.0 as f32);
    let size = || videos.latest(&source(0)).map(|frame| (frame.width(), frame.height()));
    while size() != Some(expected) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(size(), Some(expected), "the shape of the picture, not of its box");
    harness.frame().unwrap();
    let shown = videos.showing(&source(0));
    assert_eq!(
        shown.decoded_size((1280, 720)),
        Some(expected),
        "asked for again: {shown:?}"
    );
    let made = streams.stats().buffers_made;
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        streams.stats().buffers_made <= made + 1,
        "one size, the pool settles: {made} -> {}",
        streams.stats().buffers_made
    );
    drop(streams);
}
