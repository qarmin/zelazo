use std::time::Duration;

use std::sync::Arc;

use rune::native_surface::{ByteFrame, ColorInfo, Format};
use rune::{AppSpec, Cx, El, NativeSurface, Pixels, SurfaceFit, Tx, Waker, col, el, row, text};
use spike_common::StreamHandle;
use spike_common::frames::FrameRing;

use crate::{WINDOW, args, harness};

#[derive(Clone, Copy, PartialEq)]
enum Path {
    Pixels,
    Bgra,
    Nv12,
}

fn bgra(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
}

fn nv12(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    let px = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        (rgba[i] as f32, rgba[i + 1] as f32, rgba[i + 2] as f32)
    };
    let mut y_plane = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (r, g, b) = px(x, y);
            y_plane.push((0.2126 * r + 0.7152 * g + 0.0722 * b) as u8);
        }
    }
    let mut uv = Vec::with_capacity(w * h / 2);
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let (r, g, b) = px(x, y);
            let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            uv.push(((b - l) / 1.8556 + 128.0).clamp(0.0, 255.0) as u8);
            uv.push(((r - l) / 1.5748 + 128.0).clamp(0.0, 255.0) as u8);
        }
    }
    (y_plane, uv)
}

struct Video {
    path: Path,
    surfaces: Vec<NativeSurface>,
    prepared: Vec<(Arc<Vec<u8>>, Arc<Vec<u8>>)>,
    streams: Vec<StreamHandle>,
    pixels: Vec<Pixels>,
    last_seq: Vec<u64>,
    shown: Vec<u64>,
    overlay: String,
    overlay_at: f64,
    last_shown: u64,
    ring_bytes: usize,
}

fn init() -> Video {
    let a = args();
    let ring = FrameRing::generate(a.width, a.height);
    let n = a.streams;
    let path = match std::env::var("SPIKE_RUNE_VIDEO").as_deref() {
        Ok("bgra") => Path::Bgra,
        Ok("nv12") => Path::Nv12,
        _ => Path::Pixels,
    };
    harness::note("upload_path", match path {
        Path::Pixels => "rune::Pixels::set(w, h, Vec<u8>) per new frame (RGBA8 sRGB), El::pixels_fit(Fit); one Arc<[u8]>::to_vec copy per frame is forced by the API",
        Path::Bgra => "NativeSurface::push_bytes BGRA (pre-swizzled outside the timing, Vec copy per frame)",
        Path::Nv12 => "NativeSurface::push_bytes NV12 full-range (RGBA->NV12 done once outside the timing: what a decoder would hand over; 1.5 B/px)",
    });
    let prepared = if path == Path::Pixels {
        Vec::new()
    } else {
        ring.frames.iter().map(|f| match path {
            Path::Bgra => (Arc::new(bgra(f)), Arc::new(Vec::new())),
            _ => {
                let (y, uv) = nv12(f, a.width as usize, a.height as usize);
                (Arc::new(y), Arc::new(uv))
            }
        }).collect()
    };
    Video {
        path,
        surfaces: (0..n).map(|_| NativeSurface::new()).collect(),
        prepared,
        streams: (0..n).map(|i| StreamHandle::spawn(ring.clone(), a.fps, i)).collect(),
        pixels: (0..n).map(|_| Pixels::new()).collect(),
        last_seq: vec![0; n],
        shown: vec![0; n],
        overlay: "fps: -".into(),
        overlay_at: 0.0,
        last_shown: 0,
        ring_bytes: ring.bytes_per_frame(),
    }
}

fn setup(s: &mut Video, waker: Waker) {
    for sf in &s.surfaces {
        sf.set_waker(waker.clone());
    }
}

fn poll(s: &mut Video, _: f64, tx: &mut Tx) -> bool {
    let a = args();
    let t = harness::elapsed();
    let due = harness::frame_begin("video");
    let (w, h) = (a.width, a.height);
    for (i, st) in s.streams.iter().enumerate() {
        let (seq, frame) = st.latest();
        if seq != s.last_seq[i] {
            s.last_seq[i] = seq;
            match s.path {
                Path::Pixels => s.pixels[i].set(w, h, frame.to_vec()),
                path => {
                    let (a, b) = &s.prepared[(seq as usize + i) % spike_common::frames::RING_LEN];
                    let format = if path == Path::Bgra { Format::Bgra } else { Format::Nv12Full };
                    let frame = ByteFrame { width: w, height: h, format, color: ColorInfo::default(), planes: [a.to_vec(), b.to_vec()] };
                    if let Err(e) = s.surfaces[i].push_bytes(frame, seq) {
                        harness::note("surface_error", e);
                    }
                }
            }
            s.shown[i] += 1;
            harness::presented(i);
        }
    }
    let mut changed = due;
    if t - s.overlay_at >= 1.0 {
        let total: u64 = s.shown.iter().sum();
        let fps = (total - s.last_shown) as f64 / (t - s.overlay_at).max(1e-3) / s.streams.len().max(1) as f64;
        s.overlay = format!("{}x{} x{} streams, {:.1} fps/stream uploaded", w, h, s.streams.len(), fps);
        s.last_shown = total;
        s.overlay_at = t;
        changed = true;
    }
    tx.wake_after(Duration::from_secs_f64(0.5 / a.fps as f64));
    if harness::done(a, t) {
        let produced: Vec<u64> = s.streams.iter().map(StreamHandle::produced).collect();
        harness::note("frame_bytes", s.ring_bytes);
        harness::finish(a, &produced);
        tx.quit();
    }
    changed
}

fn view(s: &Video, _: &mut Cx<Video>) -> El {
    let n = s.pixels.len().max(1);
    let cols = (n as f64).sqrt().ceil() as usize;
    let rows = n.div_ceil(cols);
    let (tw, th) = (WINDOW.0 / cols as f32, WINDOW.1 / rows as f32);
    let mut grid = col().w_full().h_full();
    for r in 0..rows {
        let mut line = row().w_full().h(th);
        for c in 0..cols {
            let i = r * cols + c;
            let tile = match (s.pixels.get(i), s.surfaces.get(i)) {
                (Some(_), Some(sf)) if s.path != Path::Pixels => el().key(format!("tile{i}")).size(tw, th).native_surface(sf, SurfaceFit::Fit),
                (Some(p), _) => el().key(format!("tile{i}")).size(tw, th).pixels_fit(p, SurfaceFit::Fit),
                _ => el().size(tw, th),
            };
            line = line.child(tile);
        }
        grid = grid.child(line);
    }
    crate::debug::wrap(el().w_full().h_full().child(grid).child(
        el().key("fps").absolute(8.0, 8.0).px(8.0).py(4.0).radius(4.0).fill(rune::Color::BLACK.alpha(0.6)).child(text(s.overlay.clone()).color(rune::Color::WHITE)),
    ))
}

pub fn run() {
    crate::run(AppSpec { poll: Some(poll), setup: Some(setup), ..AppSpec::new("video", WINDOW, init, view) });
}
