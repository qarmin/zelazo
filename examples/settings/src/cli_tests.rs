use super::*;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn the_common_command_lines_parse() {
    assert_eq!(parse(args(&["--list"])).unwrap(), Command::List);
    assert!(matches!(parse(args(&[])).unwrap(), Command::Gui { control: None, .. }));
    assert_eq!(
        parse(args(&["--capture-all", "out", "--window", "400x300", "--scale", "2"])).unwrap(),
        Command::CaptureAll {
            directory: "out".into(),
            window: (400, 300),
            scale: 2.0
        }
    );
    let screen = parse(args(&[
        "--screen",
        "profile__error",
        "--theme",
        "light",
        "--png",
        "a.png",
    ]))
    .unwrap();
    assert_eq!(
        screen,
        Command::Screen {
            id: "profile__error".into(),
            theme: Builtin::Light,
            window: WINDOW,
            scale: 1.0,
            png: Some("a.png".into()),
            tree: None,
            stats: None,
            scene: None,
            poses: None,
            lint: None,
            tape: None
        }
    );
}

#[test]
fn bad_command_lines_explain_themselves() {
    for bad in [
        &["--wat"][..],
        &["--screen"],
        &["--window", "big"],
        &["--list", "--screen", "a__b"],
        &["--window", "10x"],
        &["--screen", "profile__empty", "--theme", "sepia"],
        &["--screen", "profile__empty", "--scale", "9"],
    ] {
        assert!(matches!(parse(args(bad)), Err(CliError::Usage(_))), "{bad:?}");
    }
}

#[test]
fn unknown_screens_are_reported() {
    let unknown = |id: &str| {
        run(Command::Screen {
            id: id.into(),
            theme: Builtin::Dark,
            window: WINDOW,
            scale: 1.0,
            png: None,
            tree: None,
            stats: None,
            scene: None,
            poses: None,
            lint: None,
            tape: None,
        })
    };
    assert!(matches!(unknown("nope"), Err(CliError::UnknownScreen(_))));
    assert!(matches!(unknown("profile__missing"), Err(CliError::UnknownScreen(_))));
}

#[test]
fn list_names_every_state() {
    let listed = run(Command::List).unwrap();
    assert_eq!(listed.lines().count(), 9);
    assert!(listed.lines().any(|line| line == "profile__confirm"));
}

#[test]
fn the_save_profile_options_parse_and_a_bad_rate_is_refused() {
    parse(args(&["--latency", "300", "--fail-rate", "0.5", "--list"])).unwrap();
    parse(args(&["--fail-rate", "2"])).unwrap_err();
    parse(args(&["--latency", "soon"])).unwrap_err();
    parse(args(&["--list"])).unwrap();
}
