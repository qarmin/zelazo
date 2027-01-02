use std::path::PathBuf;

use zelazo_ir::{Code, Diagnostics};
use zelazo_theme::{Scheme, Theme, ThemeChoice, load, load_choice, load_file};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("zelazo-theme-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).expect("a folder for the test");
        Self(path)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("a file in a folder")).expect("the folder");
        std::fs::write(&path, text).expect("the file");
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn codes(problems: &Diagnostics) -> Vec<Code> {
    problems.iter().map(|problem| problem.code).collect()
}

fn one(choice: &ThemeChoice) -> &Theme {
    match choice {
        ThemeChoice::Fixed(theme) => theme,
        ThemeChoice::System { .. } | ThemeChoice::FollowAccent(_) => panic!("a pair"),
    }
}

#[test]
fn a_file_extends_a_file_that_extends_a_built_in_one() {
    let folder = Folder::new("chain");
    folder.write(
        "shape/round.toml",
        "format = 1\nname = \"round\"\nextends = \"dark\"\n[radius]\nsm = 8\n[color]\naccent = \"#ff0000\"\n",
    );
    let path = folder.write(
        "brand.toml",
        "format = 1\nname = \"brand\"\nextends = \"shape/round.toml\"\n[color]\naccent = \"#00ff00\"\n",
    );
    let loaded = load_file(&path).unwrap();
    assert_eq!(loaded.files, [path, folder.0.join("shape/round.toml")]);
    let theme = one(&loaded.choice);
    assert_eq!(theme.name, "brand");
    assert_eq!(theme.radius["sm"], 8.0, "from the file it extends");
    assert_eq!(
        theme.color["accent"],
        zelazo_theme::Color::parse("#00ff00").unwrap(),
        "its own wins"
    );
    assert_eq!(
        theme.color["surface"],
        Theme::dark().color["surface"],
        "from the built-in one at the bottom"
    );
}

#[test]
fn a_file_with_light_and_dark_variants_loads_as_a_pair_with_the_shared_tokens_in_both() {
    let text = r##"
format = 1
name = "brand"

[radius]
sm = 7

[light.color]
accent = "#123456"
on_accent = "#ffffff"

[dark]
extends = "neon"

[dark.color]
accent = "#abcdef"
"##;
    let loaded = load_choice(text, None).unwrap();
    let ThemeChoice::System {
        light,
        dark,
        high_contrast: None,
    } = &loaded.choice
    else {
        panic!("one theme")
    };
    assert_eq!((light.scheme, dark.scheme), (Scheme::Light, Scheme::Dark));
    assert_eq!((light.name.as_str(), dark.name.as_str()), ("brand", "brand"));
    assert_eq!((light.radius["sm"], dark.radius["sm"]), (7.0, 7.0));
    assert_eq!(light.color["surface"], Theme::light().color["surface"]);
    assert_eq!(
        dark.color["surface"],
        Theme::neon().color["surface"],
        "the variant's own base"
    );
    assert_eq!(dark.color["accent"], zelazo_theme::Color::parse("#abcdef").unwrap());
    assert_eq!(loaded.choice.pick(Some(Scheme::Light), false).scheme, Scheme::Light);

    let problems = load(text).unwrap_err();
    assert_eq!(codes(&problems), [Code::MalformedTheme], "one theme is asked for");
    let half = load_choice("format = 1\nname = \"x\"\n[light.color]\naccent = \"#000\"\n", None).unwrap_err();
    assert_eq!(codes(&half), [Code::MalformedTheme]);
    let both = load_choice("format = 1\nname = \"x\"\nextends = \"dark\"\n[light]\n[dark]\n", None).unwrap_err();
    assert_eq!(codes(&both), [Code::MalformedTheme]);
}

#[test]
fn a_pair_takes_a_third_variant_for_high_contrast() {
    let pair = "format = 1\nname = \"brand\"\n[radius]\nsm = 7\n[light]\n[dark]\n";
    let loaded = load_choice(&format!("{pair}[high_contrast.color]\naccent = \"#00ff00\"\n"), None).unwrap();
    let theme = loaded.choice.pick(Some(Scheme::Light), true);
    assert_eq!(theme.radius["sm"], 7.0, "the shared tokens");
    assert_eq!(theme.color["accent"], zelazo_theme::Color::parse("#00ff00").unwrap());
    assert_eq!(theme.color["surface"], Theme::high_contrast().color["surface"]);
    assert_eq!(loaded.choice.pick(Some(Scheme::Light), false).scheme, Scheme::Light);

    let without = load_choice(pair, None).unwrap().choice;
    assert_eq!(
        without.pick(Some(Scheme::Light), true).scheme,
        Scheme::Light,
        "it has none"
    );
    let builtin = ThemeChoice::system(Theme::light(), Theme::dark()).following_accent();
    assert_eq!(builtin.pick(None, true).name, Theme::high_contrast().name);
    let alone = load_choice("format = 1\nname = \"x\"\n[high_contrast]\n", None).unwrap_err();
    assert_eq!(codes(&alone), [Code::MalformedTheme]);
}

#[test]
fn files_that_cannot_be_read_or_extend_each_other_are_reported() {
    let folder = Folder::new("cycle");
    let a = folder.write("a.toml", "format = 1\nname = \"a\"\nextends = \"b.toml\"\n");
    folder.write("b.toml", "format = 1\nname = \"b\"\nextends = \"a.toml\"\n");
    assert_eq!(codes(&load_file(&a).unwrap_err()), [Code::ThemeExtendsCycle]);
    let lost = folder.write("lost.toml", "format = 1\nname = \"l\"\nextends = \"missing.toml\"\n");
    assert_eq!(codes(&load_file(&lost).unwrap_err()), [Code::ThemeFileUnreadable]);
    let from_text = load("format = 1\nname = \"t\"\nextends = \"a.toml\"\n").unwrap_err();
    assert_eq!(codes(&from_text), [Code::ThemeFileUnreadable]);
    assert!(from_text.iter().all(|problem| problem.hint.is_some()));
    let unknown = load("format = 1\nname = \"t\"\nextends = \"sepia\"\n").unwrap_err();
    assert!(
        unknown.iter().any(|problem| problem.message.contains(".toml")),
        "{unknown:?}"
    );
    assert_eq!(
        codes(&load_file(&folder.0.join("nowhere.toml")).unwrap_err()),
        [Code::ThemeFileUnreadable]
    );
}
