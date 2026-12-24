//! Pictures and settings of the whole screen: `screenshot`, `screens`, `set`.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use zelazo_app::App;
use zelazo_ir::Severity;
use zelazo_raster_cpu::{CpuRenderer, Frame, RenderError, compare};
use zelazo_scene::NoAssets;
use zelazo_test::Selector;
use zelazo_theme::{Theme, ThemeChoice};

use super::{Server, WindowFrame};
use crate::{
    rpc::{HARNESS_ERROR, NO_SUCH_SCREEN, NO_WINDOW_FRAME, RpcError},
    schema::{
        FramesParams, FramesResult, ReferenceDiffDto, ScreenDto, ScreenShotDto, ScreensParams, ScreensResult,
        ScreenshotParams, ScreenshotResult, ScreenshotSource, SetParams, SetResult, ThemeDto,
    },
};

impl<A: App> Server<A> {
    pub(super) fn frames(&mut self, params: FramesParams) -> Result<FramesResult, RpcError> {
        if let Some(most) = params.keep {
            self.harness.keep_frames(most)?;
        }
        Ok(FramesResult {
            keep: self.harness.keeps_frames(),
            frames: self.harness.kept_frames()?,
        })
    }

    pub(super) fn screenshot(&mut self, params: ScreenshotParams) -> Result<ScreenshotResult, RpcError> {
        // Targets and regions are in units of layout like the tree; the picture is in physical pixels.
        let scale = self.harness.scale_factor();
        let pixels = |x: f32, y: f32, right: f32, bottom: f32| {
            let (left, top) = ((x * scale).floor().max(0.0), (y * scale).floor().max(0.0));
            (
                left as u32,
                top as u32,
                ((right * scale).ceil() - left).max(1.0) as u32,
                ((bottom * scale).ceil() - top).max(1.0) as u32,
            )
        };
        let region = match (params.target.clone(), params.region) {
            (Some(target), _) => {
                let rect = self.harness.rect(Selector::from(target))?;
                Some(pixels(rect.x, rect.y, rect.right(), rect.bottom()))
            }
            (None, Some(region)) => Some(pixels(
                region.x as f32,
                region.y as f32,
                (region.x + region.width) as f32,
                (region.y + region.height) as f32,
            )),
            (None, None) => None,
        };
        let cut = |frame: &Frame| match region {
            Some((x, y, width, height)) => frame.crop(x, y, width, height).map_err(zelazo_test::HarnessError::from),
            None => Ok(frame.clone()),
        };
        if params.overlay && params.source == ScreenshotSource::Reference {
            return Err(RpcError::invalid_params(
                "`overlay` is drawn over `source: \"window\"`; the reference frame has no overlay",
            ));
        }
        let of_window = params.source == ScreenshotSource::Window;
        if params.frame.is_some() && (params.target.is_some() || of_window) {
            return Err(RpcError::invalid_params(
                "a kept `frame` has no nodes and no pixels of the window: cut it with `region`, without `target` and `source`",
            ));
        }
        let (picture, reference) = match params.source {
            ScreenshotSource::Reference if let Some(number) = params.frame => {
                (cut(&self.harness.kept_picture(number)?)?, None)
            }
            ScreenshotSource::Reference => (cut(self.harness.frame()?)?, None),
            ScreenshotSource::Window => {
                let drawn_from = self.window_frame()?.drawn_from.clone();
                let expected = match drawn_from {
                    Some(assets) => cut(&self.harness.frame_drawn_from(&*assets)?)?,
                    None => cut(self.harness.frame()?)?,
                };
                let window = self.window_frame()?;
                let drawn = cut(&window.picture)?;
                let reference = difference(&drawn, &expected).map_err(zelazo_test::HarnessError::from)?;
                if params.overlay {
                    let mut shown = window.picture.clone();
                    CpuRenderer::new(self.harness.text_engine()).draw_over(&mut shown, &window.overlay, &NoAssets);
                    (cut(&shown)?, Some(reference))
                } else {
                    (drawn, Some(reference))
                }
            }
        };
        if let Some(path) = &params.scene {
            match params.frame {
                Some(number) => self.harness.save_kept_scene(number, path.as_ref())?,
                None => self.harness.save_scene(path.as_ref())?,
            }
        }
        let png = picture.to_png().map_err(zelazo_test::HarnessError::from)?;
        let data_base64 = match &params.path {
            Some(path) => {
                std::fs::write(path, &png).map_err(|error| zelazo_test::HarnessError::Write {
                    path: path.into(),
                    reason: error.to_string(),
                })?;
                String::new()
            }
            None => STANDARD.encode(png),
        };
        Ok(ScreenshotResult {
            width: picture.width(),
            height: picture.height(),
            mime: "image/png".to_owned(),
            data_base64,
            path: params.path,
            reference,
        })
    }

    fn window_frame(&self) -> Result<&WindowFrame, RpcError> {
        let refused =
            |reason: String| RpcError::new(NO_WINDOW_FRAME, reason).with_data(json!({"kind": "no_window_frame"}));
        let (width, height) = self.harness.window();
        match &self.window_frame {
            None => Err(refused(
                "nothing draws this application into a window, so there is only the reference frame".to_owned(),
            )),
            Some(Err(reason)) => Err(refused(reason.clone())),
            Some(Ok(frame)) if (frame.picture.width(), frame.picture.height()) != (width, height) => {
                Err(refused(format!(
                    "the window drew {}x{} pixels and the application is laid out for {width}x{height}: a resize is on its way, ask again",
                    frame.picture.width(),
                    frame.picture.height()
                )))
            }
            Some(Ok(frame)) => Ok(frame),
        }
    }

    pub(super) fn screens(&self, params: &ScreensParams) -> Result<ScreensResult, RpcError> {
        let (screen, state) = match (&params.screen, &params.state) {
            (None, None) => {
                let list = self
                    .registry
                    .names()
                    .into_iter()
                    .map(|(screen, state)| ScreenDto { screen, state })
                    .collect();
                return Ok(ScreensResult::List(list));
            }
            (Some(screen), Some(state)) => (screen, state),
            _ => return Err(RpcError::invalid_params("`screen` and `state` go together")),
        };
        let case = self.registry.find(screen, state).ok_or_else(|| {
            RpcError::new(NO_SUCH_SCREEN, format!("no screen state {screen}__{state}"))
                .with_data(json!({"kind": "no_such_screen"}))
        })?;
        let theme = self.harness.runtime().theme().clone();
        let now = self.harness.scale_factor();
        let scale = params.scale.unwrap_or(now);
        if !(scale.is_finite() && scale > 0.0) {
            return Err(RpcError::invalid_params(format!(
                "scale {scale} is not a positive number"
            )));
        }
        // The window in units of layout, shot at `scale` pixels a unit.
        let (pixels_x, pixels_y) = self.harness.window();
        let units = |pixels: u32| (pixels as f32 / now).round() as u32;
        let window = (units(pixels_x), units(pixels_y));
        let captured = case.shoot(&theme, window, scale)?;
        let pixels = |units: u32| (units as f32 * scale).round() as u32;
        let (width, height) = (pixels(window.0), pixels(window.1));
        let count = |severity| captured.diagnostics.iter().filter(|d| d.severity == severity).count();
        let parse =
            |text: &str| serde_json::from_str(text).map_err(|error| RpcError::new(HARNESS_ERROR, error.to_string()));
        Ok(ScreensResult::Shot(Box::new(ScreenShotDto {
            screen: screen.clone(),
            state: state.clone(),
            theme: theme.name,
            png: ScreenshotResult {
                width,
                height,
                mime: "image/png".to_owned(),
                data_base64: STANDARD.encode(&captured.png),
                path: None,
                reference: None,
            },
            tree: parse(&captured.tree_json)?,
            stats: parse(&captured.stats_json)?,
            errors: count(Severity::Error),
            warnings: count(Severity::Warning),
        })))
    }

    pub(super) fn set(&mut self, params: SetParams) -> Result<SetResult, RpcError> {
        if params.theme.is_none() && params.node.is_none() && !params.reset_nodes {
            return Err(RpcError::invalid_params(
                "`set` needs at least one setting: `theme`, `node` or `reset_nodes`",
            ));
        }
        #[cfg(not(feature = "live"))]
        if params.node.is_some() || params.reset_nodes {
            return Err(RpcError::invalid_params(
                "this build changes no nodes from outside: zelazo-protocol was built without its `live` feature",
            ));
        }
        if let Some(choice) = params.theme {
            self.harness.set_theme_choice(theme_of(choice)?);
        }
        if params.reset_nodes {
            self.harness.reset_nodes(None)?;
        }
        let node = match params.node {
            Some(change) => {
                let target = Selector::from(change.target);
                match (change.patch, change.reset) {
                    (Some(patch), false) => self.harness.set_node(target.clone(), patch)?,
                    (None, true) => {
                        self.harness.reset_nodes(Some(target.clone()))?;
                    }
                    _ => return Err(RpcError::invalid_params("`node` takes either `patch` or `reset: true`")),
                }
                Some(self.harness.node_json(target)?)
            }
            None => None,
        };
        Ok(SetResult { ok: true, node })
    }
}

/// A channel further than this from the reference is a difference a person sees.
const VISIBLE_DELTA: u8 = 24;

fn difference(drawn: &Frame, expected: &Frame) -> Result<ReferenceDiffDto, RenderError> {
    let any = compare(drawn, expected, 0)?;
    let visible = compare(drawn, expected, VISIBLE_DELTA)?;
    Ok(ReferenceDiffDto {
        differing_pixels: any.differing as u64,
        visible_pixels: visible.differing as u64,
        max_delta: u8::try_from(any.max_delta).unwrap_or(u8::MAX),
    })
}

const SYSTEM_THEME: &str = "system";
const SYSTEM_ACCENT_THEME: &str = "system-accent";

fn system_choice() -> ThemeChoice {
    ThemeChoice::system(Theme::light(), Theme::dark())
}

fn theme_of(choice: ThemeDto) -> Result<ThemeChoice, RpcError> {
    let loaded = match choice {
        ThemeDto::Builtin(name) if name == SYSTEM_THEME => return Ok(system_choice()),
        ThemeDto::Builtin(name) if name == SYSTEM_ACCENT_THEME => return Ok(system_choice().following_accent()),
        ThemeDto::Builtin(name) => {
            return name
                .parse()
                .map(|which| Theme::builtin(which).into())
                .map_err(|error: zelazo_ir::UnknownName| {
                    RpcError::invalid_params(format!("{error}, {SYSTEM_THEME}, {SYSTEM_ACCENT_THEME}"))
                });
        }
        ThemeDto::Toml(text) => zelazo_theme::load_choice(&text, None),
        ThemeDto::Path(path) => zelazo_theme::load_file(std::path::Path::new(&path)),
    };
    loaded.map(|loaded| loaded.choice).map_err(|problems| {
        let data = serde_json::to_value(&problems).unwrap_or(Value::Null);
        RpcError::invalid_params("the theme file has errors")
            .with_data(json!({"kind": "invalid_theme", "diagnostics": data}))
    })
}
