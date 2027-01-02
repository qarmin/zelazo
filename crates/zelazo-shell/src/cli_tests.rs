use super::*;

fn common(args: &[&str]) -> Result<Common, CliError> {
    let mut rest = args.iter().map(|arg| (*arg).to_owned());
    let mut common = Common::default();
    while let Some(arg) = rest.next() {
        if !common.take(&arg, &mut rest)? {
            return Err(CliError::Usage(format!("unknown argument {arg:?}")));
        }
    }
    Ok(common)
}

#[test]
fn shared_options_parse_into_one_mode_and_bad_mixes_are_usage_errors() {
    let gui = common(&["--gui", "--control", "/tmp/s", "--theme", "neon", "--window", "800x600"]).unwrap();
    assert_eq!(gui.theme, Some(ThemeArg::Builtin(Builtin::Neon)));
    let system = common(&["--theme", "system"]).unwrap();
    assert_eq!(system.theme, Some(ThemeArg::System));
    assert!(matches!(system.theme(), Ok(zelazo_app::ThemeChoice::System { .. })));
    let accent = common(&["--theme", "system-accent"]).unwrap();
    assert_eq!(accent.theme, Some(ThemeArg::SystemAccent));
    assert!(accent.theme().unwrap().follows_accent());
    let file = common(&["--theme", "/nowhere/brand.toml"]).unwrap();
    assert_eq!(
        file.window_options().theme_file,
        Some(PathBuf::from("/nowhere/brand.toml"))
    );
    let missing = file.theme().unwrap_err().to_string();
    assert!(missing.contains("E-THEME-012"), "{missing}");
    assert_eq!(gui.size, Some((800, 600)));
    assert_eq!(
        gui.mode().unwrap(),
        Mode::Window {
            control: Some(Control::Socket(zelazo_protocol::Endpoint::Unix("/tmp/s".into()))),
            debug_overlay: false
        }
    );
    assert_eq!(common(&["--mcp"]).unwrap().mode().unwrap(), Mode::Serve(Serve::Mcp));
    assert_eq!(
        common(&["--png", "a.png"]).unwrap().mode().unwrap(),
        Mode::Picture("a.png".into())
    );
    common(&["--png", "a.png", "--stdio"]).unwrap().mode().unwrap_err();
    assert_eq!(
        common(&["--png", "a.png", "--tree", "a.json"]).unwrap().mode().unwrap(),
        Mode::Picture(Picture {
            png: Some("a.png".into()),
            tree: Some("a.json".into()),
            stats: None,
            scene: None,
            poses: None,
            lint: None,
            tape: None,
        })
    );
    let Mode::Picture(taped) = common(&["--png", "a.png", "--tape", "a.tape.json", "--tape-ms", "300"])
        .unwrap()
        .mode()
        .unwrap()
    else {
        panic!("a picture")
    };
    assert_eq!(
        taped.tape,
        Some(TapeRequest {
            path: "a.tape.json".into(),
            input: None,
            until_ms: 300,
            strip: None
        })
    );
    common(&["--tape", "a.json"]).unwrap().mode().unwrap_err();
    common(&["--png", "a.png", "--tape-input", "{}"])
        .unwrap()
        .mode()
        .unwrap_err();
    common(&["--tree", "a.json"]).unwrap().mode().unwrap_err();
    assert_eq!(
        common(&["--control", "/tmp/s"]).unwrap().mode().unwrap(),
        Mode::Window {
            control: Some(Control::Socket(zelazo_protocol::Endpoint::Unix("/tmp/s".into()))),
            debug_overlay: false
        },
        "the window is the default"
    );
    assert_eq!(
        common(&[]).unwrap().mode().unwrap(),
        Mode::Window {
            control: None,
            debug_overlay: false
        }
    );
    common(&["--png", "a.png", "--debug-overlay"])
        .unwrap()
        .mode()
        .unwrap_err();
    assert!(
        common(&["--theme", "sepia"])
            .unwrap_err()
            .to_string()
            .contains("dark, light, neon, high_contrast, system, system-accent or a .toml file")
    );
    common(&["--window", "big"]).unwrap_err();
    let device = common(&["--window-mode", "fullscreen", "--unscaled"])
        .unwrap()
        .window_options();
    assert_eq!((device.mode, device.unscaled), (WindowMode::Fullscreen, true));
    assert_eq!(
        format!("{:?}", common(&[]).unwrap().window_options()),
        format!("{:?}", WindowOptions::default())
    );
    let error = common(&["--window-mode", "tiny"]).unwrap_err().to_string();
    assert!(error.contains("resizable, fixed, borderless, fullscreen"), "{error}");
    assert!(common(&["--tool", "2"]).is_err(), "not a shared option");
}

#[test]
fn still_opens_a_still_window_and_is_refused_by_a_headless_server() {
    assert!(common(&["--still"]).unwrap().window_options().still);
    assert!(!common(&[]).unwrap().window_options().still);
    common(&["--still", "--png", "a.png"]).unwrap().mode().unwrap();
    let error = common(&["--still", "--stdio"]).unwrap().mode().unwrap_err().to_string();
    assert!(error.contains("--still is for the window"), "{error}");
}

#[test]
fn explore_takes_its_options_and_runs_alone() {
    let Mode::Explore(request) = common(&[
        "--explore",
        "7",
        "--explore-steps",
        "40",
        "--explore-deny",
        "reset",
        "--explore-deny",
        "format",
        "--explore-design",
        "desktop",
        "--explore-fit",
        "--live",
    ])
    .unwrap()
    .mode()
    .unwrap() else {
        panic!("not an exploration");
    };
    assert_eq!(
        (request.seed, request.steps, request.deny.len(), request.live),
        (Some(7), Some(40), 2, true)
    );
    assert!(request.fit);
    assert_eq!(request.design, Some(zelazo_test::DesignFor::Desktop));
    common(&["--explore", "1", "--png", "a.png"])
        .unwrap()
        .mode()
        .unwrap_err();
    common(&["--explore", "1", "--gui"]).unwrap().mode().unwrap_err();
    common(&["--explore", "x"]).unwrap_err();
}

#[test]
fn film_takes_its_options_and_runs_alone() {
    let Mode::Film(request) = common(&["--film", "a.toml", "--film-frames", "--film-at", "0,500"])
        .unwrap()
        .mode()
        .unwrap()
    else {
        panic!("not a film");
    };
    assert_eq!(request.task, FilmTask::Frames { at: vec![0, 500] });
    assert_eq!(
        request.out_dir(std::path::Path::new("scripts/a.toml")),
        std::path::Path::new("tmp/films/a")
    );
    for wrong in [
        &["--film", "a.toml", "--png", "a.png"][..],
        &["--film", "a.toml", "--explore", "1"],
        &["--film-check"],
        &["--film", "a.toml", "--film-at", "5"],
        &["--film", "a.toml", "--film-check", "--film-frames"],
    ] {
        let error = common(wrong).unwrap().mode().unwrap_err();
        assert!(matches!(error, CliError::Usage(_)), "{wrong:?}: {error}");
    }
    common(&["--film", "a.toml", "--film-at", "x"]).unwrap_err();
}

#[test]
fn headless_serves_at_an_endpoint_and_goes_with_nothing_else() {
    assert_eq!(
        common(&["--headless", "--control", "/tmp/s"]).unwrap().mode().unwrap(),
        Mode::Serve(Serve::At(Endpoint::Unix("/tmp/s".into())))
    );
    for wrong in [
        &["--headless"][..],
        &["--headless", "--stdio"],
        &["--headless", "--control", "/tmp/s", "--gui"],
        &["--headless", "--control", "/tmp/s", "--png", "a.png"],
        &["--headless", "--control", "/tmp/s", "--debug-overlay"],
    ] {
        let error = common(wrong).unwrap().mode().unwrap_err();
        assert!(matches!(error, CliError::Usage(_)), "{wrong:?}: {error}");
    }
}

mod asking {
    use zelazo_app::{App, Element, Space, Task, ViewCx};
    use zelazo_test::Harness;
    use zelazo_widgets::{button, column, muted};

    use super::*;

    #[derive(Default)]
    struct Counter(u32);

    impl App for Counter {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            self.0 += 1;
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<()> {
            let count = muted("count", self.0.to_string());
            column(cx, "page", Space::Md, [button(cx, "add", "Add").on_press(()), count])
        }
    }

    fn asked(args: &[&str]) -> Result<String, CliError> {
        let Mode::Ask(request) = common(args)?.mode()? else {
            panic!("not a request: {args:?}");
        };
        ask(&request)
    }

    #[test]
    fn requests_need_a_method_before_their_parameters() {
        for wrong in [
            &["--ask", "/tmp/s"][..],
            &["--ask", "/tmp/s", "{}"],
            &["--ask", "/tmp/s", "tree", "{outline}"],
        ] {
            assert!(matches!(common(wrong), Err(CliError::Usage(_))), "{wrong:?}");
        }
        common(&["--gui", "--ask", "/tmp/s", "hello"])
            .unwrap()
            .mode()
            .unwrap_err();
        let error = asked(&["--ask", "/nowhere/s", "hello"]).unwrap_err().to_string();
        assert!(error.contains("/nowhere/s"), "{error}");
    }

    #[test]
    fn a_running_application_is_asked_in_order_and_answers_as_text() {
        let listener = zelazo_protocol::Listener::bind(&Endpoint::parse("127.0.0.1:0".as_ref()).unwrap()).unwrap();
        let endpoint = listener.endpoint().unwrap().to_string();
        let served = std::thread::spawn(move || {
            let mut server = Server::new(Harness::new(Counter::default()).size(200, 100));
            for _ in 0..2 {
                let stream = listener.accept().unwrap();
                serve_lines(&mut server, io::BufReader::new(stream.try_clone().unwrap()), stream).unwrap();
            }
        });
        let press = r#"{"action": "click", "target": {"key": "add"}}"#;
        let text = asked(&[
            "--ask",
            &endpoint,
            "tree",
            r#"{"outline": true}"#,
            "input",
            press,
            "diff",
            "log",
        ])
        .unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let [button, count, pressed, changed, logged] = lines.as_slice() else {
            panic!("five lines: {text}");
        };
        assert!(button.starts_with(r#"button "Add" (add) "#), "{button}");
        assert!(count.starts_with(r#"label "0" (count) "#), "{count}");
        assert!(pressed.contains("messages"), "{pressed}");
        assert_eq!(*changed, r#"label "1" (count): text "0" -> "1""#);
        assert!(logged.starts_with('{'), "an entry a line: {logged}");
        let refused = asked(&[
            "--ask",
            &endpoint,
            "clock",
            "input",
            r#"{"action": "click", "target": {"key": "gone"}}"#,
        ])
        .unwrap_err()
        .to_string();
        assert!(
            refused.contains("now_ms") && refused.contains("no_such_node"),
            "{refused}"
        );
        served.join().unwrap();
    }
}

mod shrinking {
    use zelazo_app::{App, Element, Space, Task, ViewCx};
    use zelazo_test::Harness;
    use zelazo_widgets::{button, column, dialog, muted};

    use super::super::{CliError, Data, ExploreRequest, explore, explore_shrinking};

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Add,
        Trap,
    }

    #[derive(Default)]
    struct Page {
        count: u32,
        trapped: bool,
    }

    impl App for Page {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) -> Task<Msg> {
            match msg {
                Msg::Add => self.count += 1,
                Msg::Trap => self.trapped = true,
            }
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<Msg> {
            let mut root = column(
                cx,
                "root",
                Space::Md,
                [
                    button(cx, "add", "Add").on_press(Msg::Add),
                    button(cx, "trap", "Trap").on_press(Msg::Trap),
                    muted("count", format!("{}", self.count)),
                ],
            );
            if self.trapped {
                root = root.child(dialog(cx, "stuck", "Stuck", [muted("none", "Nothing to press")]));
            }
            root
        }
    }

    fn request(shrink: bool, report: Option<std::path::PathBuf>) -> ExploreRequest {
        ExploreRequest {
            seed: Some(4),
            steps: Some(200),
            shrink,
            report,
            ..ExploreRequest::default()
        }
    }

    #[test]
    fn explore_shrinking_writes_the_shrunk_steps_and_a_test_that_replays_them() {
        let dir = std::env::temp_dir().join(format!("zelazo-cli-shrink-{}", std::process::id()));
        let build = || Harness::new(Page::default()).size(320, 240);
        let Err(CliError::App(summary)) = explore_shrinking(build, &request(true, Some(dir.clone())), Data::Mock)
        else {
            panic!("the trap is an error");
        };
        assert!(
            summary.contains("shrunk.json") && summary.contains("harness.replay"),
            "{summary}"
        );
        let steps: Vec<zelazo_test::Action> =
            serde_json::from_str(&std::fs::read_to_string(dir.join("shrunk.json")).unwrap()).unwrap();
        assert_eq!(steps, [zelazo_test::Action::Click { key: "trap".into() }]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shrinking_needs_a_start_that_can_be_repeated_and_live_data_needs_live() {
        let harness = Harness::new(Page::default()).size(320, 240);
        assert!(matches!(
            explore(harness, &request(true, None), Data::Mock),
            Err(CliError::Usage(_))
        ));
        let harness = Harness::new(Page::default()).size(320, 240);
        assert!(matches!(
            explore(harness, &request(false, None), Data::Live),
            Err(CliError::Usage(_))
        ));
    }
}

struct Cut;

impl zelazo_app::App for Cut {
    type Msg = ();

    fn update(&mut self, (): ()) -> zelazo_app::Task<()> {
        zelazo_app::Task::none()
    }

    fn view(&self, _: &zelazo_app::ViewCx) -> zelazo_app::Element<()> {
        let layout = zelazo_ir::LayoutStyle {
            size: zelazo_ir::Size {
                width: zelazo_ir::Dimension::Px(40.0),
                height: zelazo_ir::Dimension::Px(20.0),
            },
            ..zelazo_ir::LayoutStyle::default()
        };
        let style = zelazo_ir::Style::default().text_overflow(zelazo_ir::TextOverflow::Clip);
        zelazo_app::Element::container("root").child(
            zelazo_app::Element::text("title", "A title too long for it")
                .layout(layout)
                .style(style),
        )
    }
}

#[test]
fn lint_looks_at_a_screen_with_or_without_a_picture_and_a_fault_is_a_failure() {
    let Mode::Picture(asked) = common(&["--png", "a.png", "--lint", "phone"]).unwrap().mode().unwrap() else {
        panic!("not a picture");
    };
    let rules = zelazo_test::DesignFor::Phone;
    assert_eq!(asked.lint, Some(LintRequest { rules, fit: false }));
    let Mode::Picture(alone) = common(&["--lint", "phone"]).unwrap().mode().unwrap() else {
        panic!("not a picture");
    };
    assert_eq!((alone.png, alone.lint), (None, asked.lint));
    common(&["--png", "a.png", "--fit"]).unwrap().mode().unwrap_err();
    let fit = common(&["--png", "a.png", "--lint", "phone", "--fit"]).unwrap();
    assert_eq!(fit.lint_request().unwrap(), Some(LintRequest { rules, fit: true }));
    let mut harness = zelazo_test::Harness::new(Cut).size(200, 100);
    let desktop = LintRequest {
        rules: zelazo_test::DesignFor::Desktop,
        fit: true,
    };
    let told = lint(&mut harness, desktop).unwrap_err().to_string();
    assert!(told.starts_with("fault: the text of title"), "{told}");
}

#[test]
fn an_application_with_a_look_of_its_own_is_shown_in_it() {
    let text = "format = 1\nname = \"own\"\n[light.color]\nmark = \"#101010\"\n[dark.color]\nmark = \"#f0f0f0\"\n";
    let own = zelazo_theme::load_choice(text, None).unwrap().choice;
    let mark = |args: &[&str], scheme| {
        let choice = common(args).unwrap().theme_of(&own).unwrap();
        let color = choice.pick(scheme, false).color(&zelazo_ir::Token::new("color.mark"));
        color.unwrap().to_string()
    };
    let (light, dark) = (mark(&["--theme", "light"], None), mark(&["--theme", "dark"], None));
    assert_ne!(light, dark);
    assert_eq!(mark(&[], Some(zelazo_theme::Scheme::Light)), light);
    assert_eq!(mark(&["--theme", "system"], None), dark);
    let neon = common(&["--theme", "neon"]).unwrap().theme_of(&own).unwrap_err();
    assert!(neon.to_string().contains("only a light and a dark look"), "{neon}");
}

#[test]
fn a_session_is_written_by_a_window_and_summed_up_without_one() {
    let window = common(&["--session", "run.jsonl"]).unwrap();
    assert!(matches!(window.mode().unwrap(), Mode::Window { .. }));
    assert_eq!(window.window_options().session_file, Some(PathBuf::from("run.jsonl")));
    for elsewhere in [
        &["--png", "a.png"][..],
        &["--stdio"],
        &["--headless", "--control", "/tmp/s"],
    ] {
        let args = [&["--session", "run.jsonl"], elsewhere].concat();
        common(&args).unwrap().mode().unwrap_err();
    }
    let summary = common(&["--session-summary", "run.jsonl"]).unwrap();
    assert_eq!(
        summary.mode().unwrap(),
        Mode::SessionSummary(PathBuf::from("run.jsonl"))
    );
    common(&["--session-summary", "run.jsonl", "--gui"])
        .unwrap()
        .mode()
        .unwrap_err();
    let error = session_summary(Path::new("/no/such/run.jsonl"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("/no/such/run.jsonl"), "{error}");
}
