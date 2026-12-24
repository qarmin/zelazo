//! One frame as a file: its display list with the pictures it draws, so any renderer can draw it again without the
//! application (`zelazo_gpu::verify`, the `replay` example of `zelazo-gpu`).

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use zelazo_scene::{Assets, Command, DisplayList, Op, Rgba8Image};
use zelazo_theme::Color;
use zelazo_video::VideoFrame;

const FORMAT: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum SavedSceneError {
    #[error("not a saved scene: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the scene has format {0}, this build reads {FORMAT}")]
    Format(u32),
    #[error("the picture {picture:?} of the scene cannot be used: {reason}")]
    Picture { picture: String, reason: String },
}

/// What a frame was drawn from. Text is kept as text, so it looks the same only with the same fonts; a video frame is
/// kept converted to RGBA, so it no longer goes through the conversion of its own pixel format.
#[derive(Clone, Debug)]
pub struct SavedScene {
    pub size: (u32, u32),
    pub background: Color,
    pub list: DisplayList,
    pub assets: SavedAssets,
}

/// The pictures of a [`SavedScene`], by what drew them and under which name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedAssets {
    images: BTreeMap<String, Arc<Rgba8Image>>,
    canvases: BTreeMap<String, Arc<Rgba8Image>>,
    videos: BTreeMap<String, Arc<VideoFrame>>,
    masks: BTreeSet<String>,
    waiting: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Image,
    /// A white image that is there to be tinted.
    Mask,
    Canvas,
    Video,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Picture {
    kind: Kind,
    source: String,
    png_base64: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    width: u32,
    height: u32,
    background: Color,
    commands: Vec<Arc<Command>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pictures: Vec<Picture>,
    /// Videos announced whose first frame had not come.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    waiting: BTreeSet<String>,
}

impl SavedScene {
    /// The frame `list` draws on `size` pixels of `background`, with a copy of every picture it takes from `assets`.
    pub fn new(list: &DisplayList, assets: &dyn Assets, size: (u32, u32), background: Color) -> Self {
        let mut kept = SavedAssets::default();
        kept.keep(&list.commands, assets);
        Self {
            size,
            background,
            list: list.clone(),
            assets: kept,
        }
    }

    pub fn to_json(&self) -> Result<String, SavedSceneError> {
        let file = File {
            format: FORMAT,
            width: self.size.0,
            height: self.size.1,
            background: self.background,
            commands: self.list.commands.clone(),
            pictures: self.assets.pictures()?,
            waiting: self.assets.waiting.clone(),
        };
        Ok(serde_json::to_string_pretty(&file)?)
    }

    pub fn from_json(text: &str) -> Result<Self, SavedSceneError> {
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        let Header { format } = serde_json::from_str(text)?;
        if format != FORMAT {
            return Err(SavedSceneError::Format(format));
        }
        let file: File = serde_json::from_str(text)?;
        let mut assets = SavedAssets {
            waiting: file.waiting,
            ..SavedAssets::default()
        };
        for picture in file.pictures {
            assets.add(picture)?;
        }
        Ok(Self {
            size: (file.width, file.height),
            background: file.background,
            list: DisplayList {
                commands: file.commands,
            },
            assets,
        })
    }
}

impl SavedAssets {
    /// Pictures without usable pixels are left out: the renderers draw a placeholder for them as for missing ones.
    fn keep(&mut self, commands: &[Arc<Command>], assets: &dyn Assets) {
        for command in commands {
            match &command.op {
                Op::Image { source, .. } if !self.images.contains_key(source) => {
                    if let Some(image) = assets.image(source).filter(|image| image.is_consistent()) {
                        self.images.insert(source.clone(), image);
                    }
                    if assets.is_mask(source) {
                        self.masks.insert(source.clone());
                    }
                }
                Op::Canvas { source, .. } if !self.canvases.contains_key(source) => {
                    if let Some(image) = assets.canvas(source).filter(|image| image.is_consistent()) {
                        self.canvases.insert(source.clone(), image);
                    }
                }
                Op::Video { source, .. } if !self.videos.contains_key(source) => {
                    if let Some(frame) = assets.video_frame(source) {
                        self.videos.insert(source.clone(), frame);
                    } else if assets.video_waiting(source) {
                        self.waiting.insert(source.clone());
                    }
                }
                Op::Turned { commands, .. } => self.keep(commands, assets),
                _ => {}
            }
        }
    }

    fn pictures(&self) -> Result<Vec<Picture>, SavedSceneError> {
        let mut pictures = Vec::new();
        for (source, image) in &self.images {
            let kind = if self.masks.contains(source) {
                Kind::Mask
            } else {
                Kind::Image
            };
            pictures.push(picture(kind, source, (image.width, image.height), &image.data)?);
        }
        for (source, image) in &self.canvases {
            pictures.push(picture(Kind::Canvas, source, (image.width, image.height), &image.data)?);
        }
        for (source, frame) in &self.videos {
            pictures.push(picture(Kind::Video, source, frame.displayed_size(), frame.rgba8())?);
        }
        Ok(pictures)
    }

    fn add(&mut self, picture: Picture) -> Result<(), SavedSceneError> {
        let Picture {
            kind,
            source,
            png_base64,
        } = picture;
        let unusable = |reason: String| SavedSceneError::Picture {
            picture: source.clone(),
            reason,
        };
        let png = STANDARD
            .decode(png_base64)
            .map_err(|error| unusable(error.to_string()))?;
        let image = imagia::Decode::new(&png)
            .format(imagia::Format::Png)
            .run()
            .map_err(|error| unusable(error.to_string()))?;
        let (width, height) = (image.width(), image.height());
        let data = image.into_rgba8();
        if kind == Kind::Video {
            let frame = VideoFrame::rgba(width, height, data).map_err(|error| unusable(error.to_string()))?;
            self.videos.insert(source, Arc::new(frame));
            return Ok(());
        }
        let image = Arc::new(Rgba8Image { width, height, data });
        if kind == Kind::Canvas {
            self.canvases.insert(source, image);
            return Ok(());
        }
        if kind == Kind::Mask {
            self.masks.insert(source.clone());
        }
        self.images.insert(source, image);
        Ok(())
    }
}

fn picture(kind: Kind, source: &str, size: (u32, u32), rgba: &[u8]) -> Result<Picture, SavedSceneError> {
    let png = imagia::Image::from_u8(size.0, size.1, imagia::ColorType::Rgba, rgba.to_vec())
        .and_then(|image| image.encode(imagia::Encode::Png))
        .map_err(|error| SavedSceneError::Picture {
            picture: source.to_owned(),
            reason: error.to_string(),
        })?;
    Ok(Picture {
        kind,
        source: source.to_owned(),
        png_base64: STANDARD.encode(png),
    })
}

impl Assets for SavedAssets {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.images.get(source).cloned()
    }

    fn video_frame(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.videos.get(source).cloned()
    }

    fn video_waiting(&self, source: &str) -> bool {
        self.waiting.contains(source)
    }

    fn canvas(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.canvases.get(source).cloned()
    }

    fn is_mask(&self, source: &str) -> bool {
        self.masks.contains(source)
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{MediaFit, NodeKey, Sampling};
    use zelazo_layout::Rect;
    use zelazo_scene::{MemoryAssets, Part};
    use zelazo_text::SharedText;

    use super::*;
    use crate::renderer::CpuRenderer;

    fn at(key: &str, op: Op) -> Command {
        Command::new(NodeKey::new(key), Part::Content, None, op)
    }

    /// An image with every alpha, a video in planes and, in a turned layer, a canvas.
    fn scene() -> (DisplayList, MemoryAssets) {
        let data = (0..=255_u8).flat_map(|value| [value, 90, 255 - value, value]).collect();
        let picture = Rgba8Image {
            width: 16,
            height: 16,
            data,
        };
        let video = VideoFrame::i420(4, 2, vec![40, 80, 120, 160, 200, 60, 90, 30, 100, 160, 90, 200]).unwrap();
        let assets = MemoryAssets::default()
            .with("logo", picture.clone())
            .with("chart", picture)
            .with_video("camera", video);
        let tint = Color::white();
        let rect = |x| Rect::new(x, 4.0, 16.0, 16.0);
        let canvas = Op::Canvas {
            rect: rect(44.0),
            source: "chart".to_owned(),
            tint,
        };
        let commands = [
            at(
                "image",
                Op::Image {
                    rect: rect(4.0),
                    source: "logo".to_owned(),
                    fit: MediaFit::Fill,
                    tint,
                    sampling: Sampling::Linear,
                },
            ),
            at(
                "video",
                Op::Video {
                    rect: rect(24.0),
                    source: "camera".to_owned(),
                    fit: MediaFit::Fill,
                    tint,
                    sampling: Sampling::Linear,
                },
            ),
            at(
                "turned",
                Op::Turned {
                    rect: rect(44.0),
                    angle: 90.0,
                    center: [52.0, 12.0],
                    commands: vec![Arc::new(at("canvas", canvas))],
                },
            ),
        ];
        (commands.into_iter().collect(), assets)
    }

    #[test]
    fn a_scene_read_back_from_its_file_draws_the_same_pixels() {
        let (list, assets) = scene();
        let background = Color::rgb(20, 30, 40);
        let saved = SavedScene::new(&list, &assets, (64, 24), background);
        let read = SavedScene::from_json(&saved.to_json().unwrap()).unwrap();
        assert_eq!((read.size, read.background), ((64, 24), background));
        assert_eq!(read.list, list, "hashes included");
        let mut renderer = CpuRenderer::new(SharedText::new());
        let mut draw = |list: &DisplayList, assets: &dyn Assets| {
            let drawn = renderer.render(list, 64, 24, background, assets).unwrap();
            assert!(drawn.diagnostics.is_empty(), "{:?}", drawn.diagnostics);
            drawn.frame
        };
        assert_eq!(draw(&read.list, &read.assets), draw(&list, &assets));
    }

    #[test]
    fn a_picture_that_cannot_be_drawn_does_not_keep_the_scene_from_being_saved() {
        let empty = Rgba8Image {
            width: 0,
            height: 4,
            data: vec![],
        };
        let cut_short = Rgba8Image {
            width: 4,
            height: 4,
            data: vec![0; 8],
        };
        let (list, assets) = scene();
        let assets = assets.with("logo", empty).with("chart", cut_short);
        let saved = SavedScene::new(&list, &assets, (64, 24), Color::white());
        let read = SavedScene::from_json(&saved.to_json().unwrap()).unwrap();
        let mut renderer = CpuRenderer::new(SharedText::new());
        let mut draw = |assets: &dyn Assets| {
            let drawn = renderer.render(&list, 64, 24, Color::white(), assets).unwrap();
            (drawn.frame, drawn.diagnostics)
        };
        assert_eq!(
            draw(&read.assets),
            draw(&assets),
            "the same placeholders and complaints"
        );
    }

    #[test]
    fn another_format_an_unknown_field_and_a_broken_picture_are_told_apart() {
        let (list, assets) = scene();
        let text = SavedScene::new(&list, &assets, (64, 24), Color::white())
            .to_json()
            .unwrap();
        let read = |text: &str| SavedScene::from_json(text).unwrap_err();
        let newer = text.replacen("\"format\": 1", "\"format\": 2, \"later\": 0", 1);
        assert!(matches!(read(&newer), SavedSceneError::Format(2)));
        let unknown = text.replacen("\"format\": 1", "\"format\": 1, \"later\": 0", 1);
        assert!(matches!(read(&unknown), SavedSceneError::Json(_)));
        let broken = text.replacen("\"png_base64\": \"", "\"png_base64\": \"AAAA", 1);
        assert!(matches!(read(&broken), SavedSceneError::Picture { picture, .. } if picture == "logo"));
    }
}
