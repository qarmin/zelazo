use serde::Deserialize;

use super::*;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Look {
    Plain,
    Bold,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Act {
    Light { point: u32, duration_ms: u64 },
}

const SCRIPT: &str = r#"
format = 1
fps = 30
hold_ms = 500

[[variant]]
id = "plain"
label = "Plain"
setup = "plain"

[[variant]]
id = "bold"
setup = "bold"

[[film]]
file = "all.mp4"
columns = 2
crop = "bowl"
scale = 2

[[film]]
file = "one.mp4"
layout = "each"
crop = [0, 0, 100, 50]
variants = ["bold"]

[[step]]
at_ms = 0
action = "caption"
text = "Start"

[[step]]
at_ms = 200
action = "light"
point = 3
duration_ms = 200

[[step]]
at_ms = 200
action = "press"
target = "ok"
"#;

#[test]
fn a_script_reads_generic_and_own_steps_in_order() {
    let script: Script<Look, Act> = Script::parse(SCRIPT).unwrap();
    assert_eq!(script.duration_ms, 700);
    assert_eq!(script.variants[1].setup, Some(Look::Bold));
    assert_eq!(script.films[0].crop, Some(Crop::Node("bowl".to_owned())));
    assert_eq!(script.films[1].layout, Layout::Each);
    assert!(matches!(
        script.steps[1].action,
        Action::App(Act::Light {
            point: 3,
            duration_ms: 200
        })
    ));
    assert!(matches!(&script.steps[2].action, Action::Generic(Generic::Press { target }) if target == "ok"));
    assert_eq!(script.shown(&script.films[1]), vec![1]);
    assert_eq!(script.caption_at(0), "Start");
}

#[test]
fn frames_fall_on_whole_milliseconds_up_to_the_end() {
    let script: Script<Look, Act> = Script::parse(SCRIPT).unwrap();
    assert_eq!(script.frame_count(), 22);
    assert_eq!(script.frame_ms(1), 33);
    assert_eq!(script.frame_ms(21), 700);
}

#[test]
fn a_script_without_variants_has_the_main_one() {
    let script: Script<Look, Act> = Script::parse("format = 1\n[[film]]\nfile = \"a.mp4\"\n").unwrap();
    assert_eq!(script.variants.len(), 1);
    assert_eq!(script.variants[0].id, MAIN_VARIANT);
    assert_eq!(script.duration_ms, 1000);
}

fn error_of(text: &str) -> String {
    Script::<Look, Act>::parse(text).unwrap_err().to_string()
}

#[test]
fn mistakes_name_the_step_and_what_is_wrong() {
    let base = "format = 1\n[[film]]\nfile = \"a.mp4\"\n";
    let unknown = error_of(&format!("{base}[[step]]\nat_ms = 0\naction = \"fly\"\n"));
    assert!(unknown.starts_with("step 1:") && unknown.contains("fly"), "{unknown}");
    let extra = error_of(&format!(
        "{base}[[step]]\nat_ms = 0\naction = \"press\"\ntarget = \"a\"\nspeed = 2\n"
    ));
    assert!(extra.contains("speed"), "{extra}");
    let order = error_of(&format!(
        "{base}[[step]]\nat_ms = 50\naction = \"caption\"\ntext = \"\"\n[[step]]\nat_ms = 10\naction = \"caption\"\ntext = \"\"\n"
    ));
    assert!(order.starts_with("step 2:") && order.contains("before"), "{order}");
    let field = error_of(&format!("{base}[[step]]\nat_ms = 0\naction = \"light\"\npoint = 1\n"));
    assert!(field.contains("duration_ms"), "{field}");
}

#[test]
fn mistakes_in_films_and_variants_are_refused() {
    assert!(error_of("format = 2\n[[film]]\nfile = \"a.mp4\"\n").contains("format 2"));
    assert!(error_of("format = 1\n").contains("film"));
    assert!(error_of("format = 1\n[[film]]\nfile = \"a.mp4\"\nscale = 9\n").contains("scale"));
    assert!(error_of("format = 1\n[[film]]\nfile = \"a.mp4\"\nvariants = [\"x\"]\n").contains("\"x\""));
    let twice = "format = 1\n[[variant]]\nid = \"a\"\n[[variant]]\nid = \"a\"\n[[film]]\nfile = \"a.mp4\"\n";
    assert!(error_of(twice).contains("twice"));
    let setup = "format = 1\n[[variant]]\nid = \"a\"\nsetup = \"huge\"\n[[film]]\nfile = \"a.mp4\"\n";
    assert!(error_of(setup).contains("huge"));
}
