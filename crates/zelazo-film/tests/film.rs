use std::path::PathBuf;

use serde::Deserialize;
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_film::{FilmError, Production, Script};
use zelazo_ir::{Dimension, LayoutStyle, Size, Style, Token};
use zelazo_test::Harness;

const OFF: &str = "#000000";
/// A pixel of the lamp in a picture of the whole window: past the padding and the label above the tile.
const INSIDE: (u32, u32) = (12 + 5, 12 + 36 + 5);

struct Lamp {
    on: &'static str,
    lit: bool,
}

#[derive(Clone, Debug)]
enum LampMsg {
    Toggle,
}

impl App for Lamp {
    type Msg = LampMsg;

    fn update(&mut self, LampMsg::Toggle: LampMsg) -> Task<LampMsg> {
        self.lit = !self.lit;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<LampMsg> {
        let fill = if self.lit { self.on } else { OFF };
        Element::container("lamp")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(40.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some(Token::new(fill)),
                ..Style::default()
            })
            .on_press(LampMsg::Toggle)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Colour {
    Red,
    Green,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum LampAction {
    Switch,
}

struct Lamps;

impl Production for Lamps {
    type App = Lamp;
    type Variant = Colour;
    type Action = LampAction;
    type Stage = u32;

    fn harness(&self, variant: Option<&Colour>) -> Result<(Harness<Lamp>, u32), String> {
        let on = match variant {
            Some(Colour::Green) => "#00ff00",
            Some(Colour::Red) | None => "#ff0000",
        };
        Ok((Harness::new(Lamp { on, lit: false }).size(64, 48), 0))
    }

    fn act(
        &self,
        harness: &mut Harness<Lamp>,
        switches: &mut u32,
        LampAction::Switch: &LampAction,
    ) -> Result<(), String> {
        *switches += 1;
        harness.send(LampMsg::Toggle);
        Ok(())
    }
}

const SCRIPT: &str = r#"
format = 1
fps = 10
hold_ms = 300

[[variant]]
id = "red"
label = "Red"
setup = "red"

[[variant]]
id = "green"
label = "Green"
setup = "green"

[[film]]
file = "both.mp4"
crop = "lamp"
scale = 2

[[film]]
file = "whole.mp4"
layout = "each"

[[step]]
at_ms = 0
action = "caption"
text = "Off"

[[step]]
at_ms = 500
action = "switch"

[[step]]
at_ms = 1000
action = "press"
target = "lamp"
"#;

fn out(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    drop(std::fs::remove_dir_all(&dir));
    dir
}

fn script(text: &str) -> Script<Colour, LampAction> {
    Script::parse(text).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_check_carries_out_every_step_and_names_the_one_that_fails() {
    assert!(
        zelazo_film::check(&Lamps, &script(SCRIPT))
            .unwrap()
            .contains("2 variants")
    );
    let broken = SCRIPT.replace("target = \"lamp\"", "target = \"nowhere\"");
    let error = zelazo_film::check(&Lamps, &script(&broken)).unwrap_err();
    assert!(matches!(error, FilmError::Step { index: 2, .. }), "{error}");
}

#[test]
fn a_crop_outside_the_window_is_refused_before_any_frame() {
    let wide = SCRIPT.replace("crop = \"lamp\"", "crop = [40, 0, 40, 10]");
    let error = zelazo_film::check(&Lamps, &script(&wide)).unwrap_err();
    assert!(error.to_string().contains("does not lie inside"), "{error}");
}

#[test]
fn pictures_show_each_variant_as_the_steps_leave_it() {
    let dir = out("pictures");
    let written = zelazo_film::frames(&Lamps, &script(SCRIPT), &dir, &[100, 700, 1200]).unwrap();
    assert_eq!(written.len(), 9, "{written:?}");
    let picture = |name: &str| zelazo_raster_cpu::Frame::from_png(&std::fs::read(dir.join(name)).unwrap()).unwrap();
    let whole_green = picture("whole-green-000700ms.png");
    assert_eq!(whole_green.pixel(INSIDE.0, INSIDE.1), Some([0, 255, 0, 255]));
    let whole_red_after_press = picture("whole-red-001200ms.png");
    assert_eq!(
        whole_red_after_press.pixel(INSIDE.0, INSIDE.1).map(|pixel| pixel[0]),
        Some(0)
    );
    assert!(picture("both-000100ms.png").width() > 2 * 80);
}

#[test]
fn a_film_is_an_mp4_file() {
    if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let dir = out("video");
    let written = zelazo_film::render(&Lamps, &script(SCRIPT), &dir).unwrap();
    assert_eq!(written.len(), 3);
    for path in written {
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 100 && &bytes[4..8] == b"ftyp", "{}", path.display());
    }
}

#[test]
fn a_cursor_glides_to_the_target_and_rings_after_the_press_only_when_asked() {
    let with_cursor = SCRIPT.replace("format = 1", "format = 1\ncursor = true");
    let differing = |name: &str, moment: u64| {
        let plain_dir = out(&format!("{name}-plain"));
        let cursor_dir = out(&format!("{name}-cursor"));
        zelazo_film::frames(&Lamps, &script(SCRIPT), &plain_dir, &[moment]).unwrap();
        zelazo_film::frames(&Lamps, &script(&with_cursor), &cursor_dir, &[moment]).unwrap();
        let read = |dir: &PathBuf| {
            zelazo_raster_cpu::Frame::from_png(
                &std::fs::read(dir.join(format!("whole-red-{moment:06}ms.png"))).unwrap(),
            )
            .unwrap()
        };
        let (plain, cursor) = (read(&plain_dir), read(&cursor_dir));
        plain
            .data()
            .chunks(4)
            .zip(cursor.data().chunks(4))
            .filter(|(a, b)| a != b)
            .count()
    };
    assert_eq!(differing("early", 100), 0);
    assert!(differing("gliding", 900) > 0);
    assert!(differing("ringing", 1200) > 0);
}
