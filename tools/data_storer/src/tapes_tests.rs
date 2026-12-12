use super::*;

/// A tape of moments 0, 16, 32, 48 with one node per `(path, xs)`: its x at rest, then at each moment.
fn tape(nodes: &[(&str, [f32; 5])], fill: &str) -> Tape {
    let look = |x: f32| Some(serde_json::json!({"drawn": [x, 10.0, 40.0, 20.0], "fill": fill}));
    let tracks: Vec<_> = nodes
        .iter()
        .map(|(path, [rest, xs @ ..])| {
            serde_json::json!({"path": path, "node": format!("box ({path})"), "rest": look(*rest),
                "looks": xs.iter().map(|x| look(*x)).collect::<Vec<_>>()})
        })
        .collect();
    let json = serde_json::json!({"format": 1, "at_ms": [0, 16, 32, 48], "animating": [true, true, false, false],
        "tracks": tracks});
    parse(json.to_string().as_bytes()).unwrap()
}

#[test]
fn the_same_run_twice_says_nothing() {
    let run = || tape(&[("a", [0.0, 10.0, 20.0, 30.0, 30.0])], "#112233");
    assert_eq!(changes(&run(), &run()), Vec::<String>::new());
}

#[test]
fn another_curve_another_length_and_another_end_are_told_in_words() {
    let before = tape(&[("a", [0.0, 10.0, 20.0, 30.0, 30.0])], "#112233");
    let eased = tape(&[("a", [0.0, 5.0, 25.0, 30.0, 30.0])], "#112233");
    assert_eq!(
        changes(&before, &eased),
        ["box (a) x at 16 ms is 25 px instead of 20 px"]
    );
    let longer = tape(&[("a", [0.0, 10.0, 20.0, 25.0, 30.0])], "#112233");
    assert_eq!(
        changes(&before, &longer),
        [
            "the screen settles at 48 ms instead of 32 ms",
            "box (a) moves 0-48 ms instead of 0-32 ms"
        ]
    );
    let further = tape(&[("a", [0.0, 10.0, 20.0, 40.0, 40.0])], "#11223380");
    assert_eq!(
        changes(&before, &further),
        [
            "box (a) ends with x 40 px instead of 30 px",
            "box (a) starts with fill #11223380 instead of #112233",
            "box (a) ends with fill #11223380 instead of #112233"
        ]
    );
}

#[test]
fn an_animation_that_appears_or_disappears_and_many_alike_are_one_sentence() {
    let moving = [0.0, 10.0, 20.0, 30.0, 30.0];
    let before = tape(&[("a", moving), ("b", moving), ("c", moving)], "#112233");
    let after = tape(&[("d", moving)], "#112233");
    assert_eq!(
        changes(&before, &after),
        [
            "box (a) and 2 more nodes no longer animates (it moved 0-32 ms)",
            "box (d) animates now, 0-32 ms"
        ]
    );
}

#[test]
fn a_tape_of_another_format_or_with_missing_looks_is_refused() {
    let other = r#"{"format": 3, "at_ms": [], "tracks": []}"#;
    assert!(parse(other.as_bytes()).unwrap_err().contains("format 3"));
    let short =
        r##"{"format": 1, "at_ms": [0, 16], "tracks": [{"path": "a", "node": "a", "rest": null, "looks": [null]}]}"##;
    assert!(parse(short.as_bytes()).unwrap_err().contains("1 looks for 2 moments"));
    let unknown = r#"{"format": 1, "at_ms": [], "tracks": [], "speed": 2}"#;
    parse(unknown.as_bytes()).unwrap_err();
}

#[test]
fn tapes_belong_to_the_longest_screen_their_name_starts_with() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "home/a.tape.json",
        "home/a.switch.tape.json",
        "home/a.b.tape.json",
        "lost.tape.json",
    ] {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}").unwrap();
    }
    let screens = ["home/a".to_owned(), "home/a.b".to_owned()];
    let found = tapes_of(dir.path(), screens.iter());
    let keys: Vec<(&str, &str)> = found
        .keys()
        .map(|(screen, name)| (screen.as_str(), name.as_str()))
        .collect();
    assert_eq!(keys, [("home/a", ""), ("home/a", "switch"), ("home/a.b", "")]);
}

#[test]
fn a_spinner_turning_at_another_speed_is_told_in_degrees_the_short_way_round() {
    let spinner = |turns: [f32; 4]| {
        let look = |turn: f32| serde_json::json!({"drawn": [0.0, 0.0, 20.0, 20.0], "turn": turn});
        let json = serde_json::json!({"format": 2, "at_ms": [0, 16, 32, 48], "tracks": [{"path": "s",
            "node": "spinner (s)", "rest": look(0.0), "looks": turns.map(look)}]});
        parse(json.to_string().as_bytes()).unwrap()
    };
    let before = spinner([30.0, 60.0, 90.0, 120.0]);
    assert_eq!(
        changes(&before, &spinner([30.0, 60.0, 90.0, 120.2])),
        Vec::<String>::new()
    );
    assert_eq!(
        changes(&before, &spinner([30.0, 60.0, 270.0, 120.0])),
        ["spinner (s) turn at 32 ms is 270 deg instead of 90 deg"]
    );
    assert_eq!(
        changes(
            &spinner([350.0, 60.0, 90.0, 120.0]),
            &spinner([10.0, 60.0, 90.0, 120.0])
        ),
        ["spinner (s) turn at 0 ms is 10 deg instead of 350 deg"],
        "20 degrees apart across a whole turn"
    );
}
