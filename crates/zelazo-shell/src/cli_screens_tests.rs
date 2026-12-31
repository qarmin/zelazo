use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, ScreenCase};

use super::*;

const DEFAULTS: ScreenDefaults = ScreenDefaults {
    window: (120, 80),
    theme: Builtin::Light,
};
const LONG_WORD: &str = "Donaudampfschifffahrtsgesellschaftskapitaen";

struct Page(&'static str);

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        Element::text("words", self.0)
    }
}

fn registry() -> Result<Registry, HarnessError> {
    let mut registry = Registry::new();
    for (screen, state, words) in [
        ("page", "full", "All of it"),
        ("page", "cut", LONG_WORD),
        ("a__b", "c", "Deep"),
    ] {
        registry.add(ScreenCase::new(screen, state, move |theme, (width, height)| {
            Harness::new(Page(words)).theme(theme).size(width, height)
        }))?;
    }
    Ok(registry)
}

fn run(args: &[&str]) -> Result<Option<String>, CliError> {
    let mut rest = args.iter().map(|arg| (*arg).to_owned());
    let (mut common, mut screens) = (Common::default(), Screens::default());
    while let Some(arg) = rest.next() {
        assert!(
            common.take(&arg, &mut rest)? || screens.take(&arg, &mut rest)?,
            "{arg} belongs to neither"
        );
    }
    screens.run(&common, DEFAULTS, registry)
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("zelazo-cli-screens-{}-{name}", std::process::id()));
    _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn the_states_are_listed_and_what_is_not_asked_is_left_to_the_application() {
    assert_eq!(
        run(&["--list"]).unwrap().as_deref(),
        Some("page__full\npage__cut\na__b__c")
    );
    assert_eq!(run(&["--png", "x.png"]).unwrap(), None);
}

#[test]
fn a_state_is_written_into_a_new_folder_also_when_its_screen_has_the_separator_in_its_name() {
    let folder = folder("one");
    let (png, tree) = (folder.join("in/a.png"), folder.join("in/a.json"));
    let said = run(&[
        "--screen",
        "a__b__c",
        "--png",
        png.to_str().unwrap(),
        "--tree",
        tree.to_str().unwrap(),
    ]);
    assert_eq!(said.unwrap().as_deref(), Some("a__b__c (light): 0 diagnostics"));
    assert!(std::fs::read(png).unwrap().starts_with(b"\x89PNG"));
    assert!(std::fs::read_to_string(tree).unwrap().contains("Deep"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_lint_of_a_state_is_an_error_only_when_it_finds_something() {
    run(&["--screen", "page__full", "--lint", "desktop"]).unwrap();
    let found = run(&["--screen", "page__cut", "--lint", "desktop"])
        .unwrap_err()
        .to_string();
    assert!(found.contains("words"), "{found}");
}

#[test]
fn an_unknown_state_a_picture_to_nowhere_and_two_wishes_are_refused() {
    for (args, reason) in [
        (&["--screen", "page__gone", "--png", "x.png"][..], "--list"),
        (&["--screen", "page__full"], "--png"),
        (&["--screen", "page__full", "--list"], "choose one"),
        (
            &["--screen", "page__full", "--png", "x.png", "--theme", "system"],
            "built-in",
        ),
        (
            &["--screen", "page__full", "--png", "x.png", "--poses", "stem"],
            "--screen goes with",
        ),
    ] {
        let error = run(args).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn every_state_is_captured_in_every_theme() {
    let folder = folder("all");
    let said = run(&["--capture-all", folder.to_str().unwrap()]).unwrap().unwrap();
    assert!(
        said.starts_with(&format!("{} pictures", 3 * Builtin::ALL.len())),
        "{said}"
    );
    std::fs::remove_dir_all(folder).unwrap();
}
