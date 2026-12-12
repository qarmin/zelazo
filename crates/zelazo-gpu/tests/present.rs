//! Needs a graphics adapter (a software one such as lavapipe is enough). Where none can exist, such as the static
//! aarch64 build under qemu, `ZELAZO_NO_GPU=1` says so and the tests pass without drawing.

use zelazo_gpu::{
    FramePresenter, Gpu, GpuError, GpuTimer, OffscreenTarget, PixelRect, TIMER_FEATURES, read_pixels, wgpu,
};

const SIZE: (u32, u32) = (64, 40);

fn gpu() -> Option<&'static Gpu> {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return None;
    }
    Some(Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none"))
}

fn pattern(seed: u8) -> Vec<u8> {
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

fn shown(gpu: &Gpu, presenter: &FramePresenter, target: &OffscreenTarget) -> Vec<u8> {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    presenter.draw(&mut encoder, &target.view);
    gpu.queue.submit([encoder.finish()]);
    read_pixels(&gpu.device, &gpu.queue, target).expect("pixels read back")
}

#[test]
fn a_frame_arrives_on_the_target_byte_for_byte() {
    let Some(gpu) = gpu() else { return };
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut presenter = FramePresenter::new(&gpu.device, OffscreenTarget::FORMAT);
    let frame = pattern(7);
    let stats = presenter.upload(&gpu.device, &gpu.queue, SIZE, &frame, None).unwrap();
    assert!(stats.reallocated);
    assert_eq!((stats.regions, stats.bytes), (1, frame.len()));
    assert_eq!(shown(gpu, &presenter, &target), frame);
}

#[test]
fn the_frame_is_read_back_as_rgba_whatever_the_format_of_the_surface() {
    let Some(gpu) = gpu() else { return };
    let frame = pattern(7);
    for format in [
        OffscreenTarget::FORMAT,
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
    ] {
        let mut presenter = FramePresenter::new(&gpu.device, format);
        assert_eq!(
            presenter.read_pixels(&gpu.device, &gpu.queue).unwrap(),
            None,
            "no frame yet"
        );
        presenter.upload(&gpu.device, &gpu.queue, SIZE, &frame, None).unwrap();
        let read = presenter.read_pixels(&gpu.device, &gpu.queue).unwrap();
        assert_eq!(read, Some((SIZE, frame.clone())), "{format:?}");
    }
    // A scene renderer draws into a texture of the surface's own format, blue first.
    let mut canvas = FramePresenter::for_canvas(&gpu.device, wgpu::TextureFormat::Bgra8Unorm);
    let view = canvas.canvas(&gpu.device, SIZE).unwrap().0.clone();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..wgpu::RenderPassDescriptor::default()
    }));
    gpu.queue.submit([encoder.finish()]);
    let (size, pixels) = canvas.read_pixels(&gpu.device, &gpu.queue).unwrap().unwrap();
    assert_eq!(size, SIZE);
    assert!(
        pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [255, 0, 0, 255]),
        "red stays red"
    );
}

#[test]
fn only_the_damaged_regions_are_uploaded() {
    let Some(gpu) = gpu() else { return };
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut presenter = FramePresenter::new(&gpu.device, OffscreenTarget::FORMAT);
    let (before, after) = (pattern(7), pattern(99));
    presenter.upload(&gpu.device, &gpu.queue, SIZE, &before, None).unwrap();
    let region = PixelRect {
        x: 10,
        y: 5,
        width: 20,
        height: 8,
    };
    let stats = presenter
        .upload(&gpu.device, &gpu.queue, SIZE, &after, Some(&[region]))
        .unwrap();
    assert_eq!(
        stats,
        zelazo_gpu::UploadStats {
            regions: 1,
            bytes: 20 * 8 * 4,
            reallocated: false
        }
    );
    let pixels = shown(gpu, &presenter, &target);
    for (index, (got, (old, new))) in pixels.chunks(4).zip(before.chunks(4).zip(after.chunks(4))).enumerate() {
        let (x, y) = (index as u32 % SIZE.0, index as u32 / SIZE.0);
        let inside = (10..30).contains(&x) && (5..13).contains(&y);
        assert_eq!(got, if inside { new } else { old }, "pixel {x},{y}");
    }
}

#[test]
fn nothing_uploaded_means_no_damage_and_an_untouched_texture() {
    let Some(gpu) = gpu() else { return };
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut presenter = FramePresenter::new(&gpu.device, OffscreenTarget::FORMAT);
    let frame = pattern(3);
    presenter.upload(&gpu.device, &gpu.queue, SIZE, &frame, None).unwrap();
    let stats = presenter
        .upload(&gpu.device, &gpu.queue, SIZE, &pattern(50), Some(&[]))
        .unwrap();
    assert_eq!((stats.regions, stats.bytes), (0, 0));
    assert_eq!(shown(gpu, &presenter, &target), frame);
}

#[test]
fn a_new_size_replaces_the_texture_and_ignores_the_damage_list() {
    let Some(gpu) = gpu() else { return };
    let mut presenter = FramePresenter::new(&gpu.device, OffscreenTarget::FORMAT);
    presenter
        .upload(&gpu.device, &gpu.queue, SIZE, &pattern(1), None)
        .unwrap();
    let small = vec![200_u8; 8 * 4 * 4];
    let stats = presenter
        .upload(&gpu.device, &gpu.queue, (8, 4), &small, Some(&[]))
        .unwrap();
    assert!(stats.reallocated);
    assert_eq!(stats.bytes, small.len());
    let target = OffscreenTarget::new(&gpu.device, 8, 4);
    assert_eq!(shown(gpu, &presenter, &target), small);
}

#[test]
fn a_frame_with_the_wrong_number_of_bytes_is_refused() {
    let Some(gpu) = gpu() else { return };
    let mut presenter = FramePresenter::new(&gpu.device, OffscreenTarget::FORMAT);
    let error = presenter
        .upload(&gpu.device, &gpu.queue, SIZE, &[0; 16], None)
        .unwrap_err();
    assert!(matches!(error, GpuError::FrameSize { actual: 16, .. }), "{error}");
}

#[test]
fn the_gpu_time_of_a_frame_comes_back_frames_later_without_waiting() {
    let Some(gpu) = gpu() else { return };
    let Some(mut timer) = GpuTimer::new(&gpu.device, &gpu.queue) else {
        assert!(
            !gpu.device.features().contains(TIMER_FEATURES),
            "a device that can time gets a timer"
        );
        return;
    };
    assert_eq!(timer.latest_us(&gpu.device), None, "nothing measured yet");
    let target = OffscreenTarget::new(&gpu.device, SIZE.0, SIZE.1);
    let mut presenter = FramePresenter::new(&gpu.device, OffscreenTarget::FORMAT);
    presenter
        .upload(&gpu.device, &gpu.queue, SIZE, &pattern(5), None)
        .unwrap();
    let mut timed_frames = 0;
    for _ in 0..4 {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let Some(timing) = timer.begin(&mut encoder) else {
            continue;
        };
        presenter.draw(&mut encoder, &target.view);
        let timed = timer.end(&mut encoder, timing);
        gpu.queue.submit([encoder.finish()]);
        timer.submitted(timed);
        timed_frames += 1;
    }
    assert_eq!(timed_frames, 3, "a fourth frame finds every slot waiting for the GPU");
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let measured = timer.latest_us(&gpu.device).expect("the frames came back");
    assert!(measured < 1_000_000, "{measured} us for one small copy");
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(timer.begin(&mut encoder).is_some(), "read slots are free again");
}
