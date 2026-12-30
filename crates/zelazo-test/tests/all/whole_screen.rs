//! The one-call look over a screen: what a clip cuts at the side, and every combo box list opened in turn.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Role, Size};
use zelazo_test::{DesignRules, Harness, check_screen, check_screen_fit};
use zelazo_widgets::{ComboInput, ComboOptions, ComboState, DropdownInput, DropdownState, column, combo_box, dropdown};

const FIELD_WIDTH: f32 = 160.0;

struct Page {
    wide_button: bool,
    open: DropdownState,
}

impl App for Page {
    type Msg = DropdownInput;

    fn update(&mut self, input: DropdownInput) -> Task<DropdownInput> {
        self.open.apply(input, &["Small", "Medium", "Large"]);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DropdownInput> {
        let button = Element::new("wide", Role::Button)
            .named("Wide")
            .on_press(DropdownInput::Close)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(if self.wide_button { 200.0 } else { 60.0 }),
                    height: Dimension::Px(30.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            });
        let narrow = Element::container("narrow")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(40.0),
                },
                shrink: 0.0,
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(button);
        let size = dropdown(
            cx,
            "size",
            "Size",
            &["Small", "Medium", "Large"],
            &self.open,
            FIELD_WIDTH,
            |input| input,
        );
        column(cx, "page", Space::Md, [narrow, size])
    }
}

fn page(wide_button: bool) -> Harness<Page> {
    Harness::new(Page {
        wide_button,
        open: DropdownState::default(),
    })
    .size(400, 300)
}

#[test]
fn a_box_wider_than_the_clip_around_it_is_a_side_cut() {
    let cuts = page(true).side_cuts().unwrap();
    assert_eq!(cuts.len(), 1, "{cuts:?}");
    assert_eq!(cuts[0].key, "wide");
    assert!(cuts[0].by > 90.0, "{cuts:?}");
    assert_eq!(page(false).side_cuts().unwrap(), []);
}

#[test]
fn a_screen_is_looked_over_with_every_combo_box_list_open() {
    let whole = check_screen("page", &DesignRules::desktop(), || page(false));
    whole.assert_whole();
    assert_eq!(whole.combos_opened, 1);
    let cut = check_screen("page", &DesignRules::desktop(), || page(true));
    assert!(
        cut.problems.iter().any(|line| line.contains("wide")),
        "{:?}",
        cut.problems
    );
    assert_eq!(cut.combos_opened, 1);
}

#[test]
fn a_registry_is_looked_over_in_every_theme_and_window() {
    use zelazo_test::{Registry, ScreenCase};
    use zelazo_theme::Theme;
    let mut registry = Registry::new();
    for (state, wide) in [("plain", false), ("wide", true)] {
        registry
            .add(ScreenCase::new("page", state, move |theme, window| {
                page(wide).theme(theme).size(window.0, window.1)
            }))
            .unwrap();
    }
    let themes = [Theme::dark(), Theme::light()];
    let all = registry.check_all(&DesignRules::desktop(), &themes, &[(400, 300), (800, 600)]);
    assert_eq!(all.combos_opened, 8);
    assert!(
        all.problems.iter().all(|line| line.contains("page/wide")),
        "{:?}",
        all.problems
    );
    assert!(!all.problems.is_empty());
}

const LONGEST: &str = "A value from the data of the user that goes on and on and on, far past any field made for it, because nobody limited it";

struct LongValues {
    open: DropdownState,
}

impl App for LongValues {
    type Msg = DropdownInput;

    fn update(&mut self, input: DropdownInput) -> Task<DropdownInput> {
        self.open.apply(input, &["Short", LONGEST]);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DropdownInput> {
        let long = dropdown(
            cx,
            "long",
            "Long",
            &["Short", LONGEST],
            &self.open,
            FIELD_WIDTH,
            |input| input,
        );
        column(cx, "page", Space::Md, [long])
    }
}

#[test]
fn a_dropdown_with_a_very_long_value_is_whole_open_and_closed_in_a_small_window() {
    for picked in [0, 1] {
        for window in [(320, 200), (800, 600)] {
            let what = format!("picked {picked} {window:?}");
            let whole = check_screen_fit(&what, &DesignRules::desktop(), || {
                Harness::new(LongValues {
                    open: DropdownState {
                        selected: Some(picked),
                        ..DropdownState::default()
                    },
                })
                .size(window.0, window.1)
            });
            whole.assert_whole();
            assert_eq!(whole.combos_opened, 1);
        }
    }
}

struct LongCombo {
    options: ComboOptions,
    state: ComboState,
}

impl App for LongCombo {
    type Msg = ComboInput;

    fn update(&mut self, input: ComboInput) -> Task<ComboInput> {
        self.state.apply(input, &self.options);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ComboInput> {
        let combo = combo_box(cx, "fruit", "Fruit", &self.options, &self.state).build(|input| input);
        column(cx, "page", Space::Md, [combo])
    }
}

#[test]
fn a_combo_box_with_a_very_long_value_is_whole_open_and_closed_in_a_small_window() {
    for window in [(320, 200), (800, 600)] {
        let what = format!("{window:?}");
        let whole = check_screen_fit(&what, &DesignRules::desktop(), || {
            Harness::new(LongCombo {
                options: ComboOptions::new(["Short", LONGEST]),
                state: ComboState::new(LONGEST),
            })
            .size(window.0, window.1)
        });
        whole.assert_whole();
        assert_eq!(whole.combos_opened, 1);
    }
}
