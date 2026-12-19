use std::{collections::HashMap, sync::Arc};

use web_time::Instant;
use zelazo_app::App;
use zelazo_gpu::PixelRect;
use zelazo_scene::{Assets, Command, DisplayList, Op, Rgba8Image};
use zelazo_test::HarnessError;
use zelazo_theme::Color;
use zelazo_video::VideoFrame;

use crate::session::Session;

type Images = HashMap<String, Arc<Rgba8Image>>;
type Frames = HashMap<String, Arc<VideoFrame>>;

/// The pixels one display list refers to, taken when the frame is built: the application may replace an image or
/// a video frame while the render thread still draws this one.
#[derive(Default)]
pub(crate) struct Media {
    images: Images,
    videos: Frames,
    canvases: Images,
    /// Announced video streams without a frame yet.
    waiting: Vec<String>,
}

impl Media {
    /// The pixels of the commands at `places` of `list`, the commands of a turned layer among them included.
    fn of(list: &DisplayList, places: &[usize], assets: &dyn Assets) -> Self {
        let mut media = Self::default();
        for command in places.iter().filter_map(|&place| list.commands.get(place)) {
            media.take(command, assets);
        }
        media
    }

    fn take(&mut self, command: &Command, assets: &dyn Assets) {
        fn keep<T>(into: &mut HashMap<String, Arc<T>>, source: &str, find: impl FnOnce() -> Option<Arc<T>>) {
            if !into.contains_key(source)
                && let Some(image) = find()
            {
                into.insert(source.to_owned(), image);
            }
        }
        match &command.op {
            Op::Image { source, .. } => keep(&mut self.images, source, || assets.image(source)),
            Op::Video { source, .. } => {
                keep(&mut self.videos, source, || assets.video_frame(source));
                if !self.videos.contains_key(source.as_str())
                    && assets.video_waiting(source)
                    && !self.waiting.contains(source)
                {
                    self.waiting.push(source.clone());
                }
            }
            Op::Canvas { source, .. } => keep(&mut self.canvases, source, || assets.canvas(source)),
            Op::Turned { commands, .. } => {
                for command in commands {
                    self.take(command, assets);
                }
            }
            _ => {}
        }
    }
}

impl Assets for Media {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.images.get(source).cloned()
    }

    fn video_frame(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.videos.get(source).cloned()
    }

    fn video_waiting(&self, source: &str) -> bool {
        self.waiting.iter().any(|waiting| waiting == source)
    }

    fn canvas(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.canvases.get(source).cloned()
    }
}

pub(crate) enum Content {
    /// For the GPU renderer.
    #[cfg_attr(
        not(any(feature = "wgpu", feature = "glow")),
        expect(dead_code, reason = "a build without a GPU renderer reads no display list")
    )]
    Scene {
        list: Arc<DisplayList>,
        background: Color,
        media: Arc<Media>,
    },
    /// The frame of the CPU renderer, row by row.
    Pixels(Vec<u8>),
}

impl Content {
    pub fn into_pixels(self) -> Option<Vec<u8>> {
        match self {
            Self::Pixels(pixels) => Some(pixels),
            Self::Scene { .. } => None,
        }
    }
}

/// Everything the painter needs to show one frame, owned, so that it can cross to the render thread.
pub(crate) struct Frame {
    pub size: (u32, u32),
    pub content: Content,
    /// `None` when everything may have changed, an empty list when nothing did.
    pub damage: Option<Vec<PixelRect>>,
    pub overlay: Option<DisplayList>,
    /// When the window thread began building it.
    pub started: Instant,
}

/// The current frame of the session, or `None` when the window already shows it (`stale` says it does not) or
/// when the window has another size, because a resize is on its way and that event paints at the new size.
/// `spare` is a pixel buffer of an earlier frame to fill again.
pub(crate) fn build<A: App>(
    session: &mut Session<A>,
    on_gpu: bool,
    window: (u32, u32),
    stale: bool,
    spare: &mut Option<Vec<u8>>,
) -> Result<Option<Frame>, HarnessError> {
    let started = Instant::now();
    let (size, content, damage, overlay) = if on_gpu {
        *spare = None;
        let scene = session.scene()?;
        let content = Content::Scene {
            media: Arc::new(Media::of(&scene.list, &scene.media, scene.assets)),
            list: scene.list,
            background: scene.background,
        };
        (scene.size, content, scene.damage, scene.overlay)
    } else {
        let paint = session.paint()?;
        let pixels = refresh(spare.take(), paint.rgba, paint.size.0, paint.damage.as_deref());
        (paint.size, Content::Pixels(pixels), paint.damage, paint.overlay)
    };
    let unchanged = damage.as_ref().is_some_and(Vec::is_empty);
    if size != window || (unchanged && !stale) {
        *spare = content.into_pixels();
        return Ok(None);
    }
    Ok(Some(Frame {
        size,
        content,
        damage,
        overlay,
        started,
    }))
}

/// `rgba` in a buffer: only the damaged rows of `spare`, which holds the previous paint (only `build` paints, and
/// one frame is in flight), else all of it.
fn refresh(spare: Option<Vec<u8>>, rgba: &[u8], width: u32, damage: Option<&[PixelRect]>) -> Vec<u8> {
    let mut pixels = spare.unwrap_or_default();
    let Some(regions) = damage.filter(|_| pixels.len() == rgba.len()) else {
        pixels.clear();
        pixels.extend_from_slice(rgba);
        return pixels;
    };
    let stride = width as usize * 4;
    for region in regions {
        let columns = region.x as usize * 4..(region.x as usize + region.width as usize) * 4;
        for row in region.y as usize..region.y as usize + region.height as usize {
            let bytes = row * stride + columns.start..row * stride + columns.end;
            if let (Some(to), Some(from)) = (pixels.get_mut(bytes.clone()), rgba.get(bytes)) {
                to.copy_from_slice(from);
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use zelazo_layout::Rect;
    use zelazo_scene::{Command, MemoryAssets, Part};

    use super::*;

    fn command(key: &str, op: Op) -> Command {
        Command {
            key: key.into(),
            part: Part::Content,
            clip: None,
            clip_radii: zelazo_scene::Radii::ZERO,
            hash: 0,
            op,
            moved: None,
            turn: None,
        }
    }

    #[test]
    fn refresh_copies_the_damaged_pixels_into_the_previous_paint() {
        let previous: Vec<u8> = (0..4 * 3 * 4).map(|byte| byte as u8).collect();
        let current: Vec<u8> = previous.iter().map(|byte| byte + 100).collect();
        let region = PixelRect {
            x: 1,
            y: 1,
            width: 2,
            height: 2,
        };
        let refreshed = refresh(Some(previous.clone()), &current, 4, Some(&[region]));
        for (index, byte) in refreshed.iter().enumerate() {
            let (x, y) = (index / 4 % 4, index / 16);
            let damaged = (1..3).contains(&x) && (1..3).contains(&y);
            assert_eq!(*byte, if damaged { current[index] } else { previous[index] }, "{x},{y}");
        }
        assert_eq!(refresh(Some(previous), &current, 4, None), current);
        assert_eq!(
            refresh(Some(vec![0; 4]), &current, 4, Some(&[region])),
            current,
            "another size"
        );
        assert_eq!(refresh(None, &current, 4, Some(&[])), current);
    }

    #[test]
    fn media_keeps_the_pixels_the_list_refers_to() {
        let pixel = Rgba8Image {
            width: 1,
            height: 1,
            data: vec![1, 2, 3, 255],
        };
        let assets = MemoryAssets::default()
            .with("photo", pixel.clone())
            .with("turned", pixel.clone())
            .with("unused", pixel.clone());
        let rect = Rect::new(0.0, 0.0, 1.0, 1.0);
        let list = DisplayList::from_iter(vec![
            command(
                "a",
                Op::Image {
                    rect,
                    source: "photo".to_owned(),
                    fit: zelazo_ir::MediaFit::Fill,
                    tint: zelazo_theme::Color::white(),
                    sampling: zelazo_ir::Sampling::Linear,
                },
            ),
            command(
                "b",
                Op::Video {
                    rect,
                    source: "missing".to_owned(),
                    fit: zelazo_ir::MediaFit::Fill,
                    tint: Color::white(),
                    sampling: zelazo_ir::Sampling::Linear,
                },
            ),
            command(
                "c",
                Op::Turned {
                    rect,
                    angle: 10.0,
                    center: [0.5, 0.5],
                    commands: vec![std::sync::Arc::new(command(
                        "d",
                        Op::Image {
                            rect,
                            source: "turned".to_owned(),
                            fit: zelazo_ir::MediaFit::Fill,
                            tint: Color::white(),
                            sampling: zelazo_ir::Sampling::Linear,
                        },
                    ))],
                },
            ),
        ]);
        let media = Media::of(&list, &[0, 1, 2], &assets);
        drop(assets);
        assert_eq!(media.image("photo").as_deref(), Some(&pixel));
        assert_eq!(media.image("turned").as_deref(), Some(&pixel), "a turned layer's too");
        assert!(media.image("unused").is_none(), "only what the frame draws");
        assert!(media.video_frame("photo").is_none(), "kept per kind");
        assert!(media.video_frame("missing").is_none());
    }
}
