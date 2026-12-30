//! Texts a virtual list or grid cuts have a hint with the whole of them.

use zelazo_app::{App, Element, TOOLTIP_DELAY_MS, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size, Style, TextOverflow};
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_widgets::{virtual_grid, virtual_list, with_tooltip};

#[derive(Clone, Copy)]
enum Shape {
    List,
    Grid,
    /// The list in a pane whose keys are its own.
    Pane,
    /// The pane in another one.
    PaneInPane,
}

impl Shape {
    fn scope(self) -> &'static str {
        match self {
            Self::List | Self::Grid => "",
            Self::Pane => "left:",
            Self::PaneInPane => "outer:left:",
        }
    }
}

struct Names(Shape);

/// A row whose text has no room for one letter.
const SQUEEZED: usize = 3;

const LONG: &str = "A name that is much longer than its row in the list is wide";

impl App for Names {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let name = |cx: &ViewCx, index: usize| {
            let key = format!("name-{index}");
            let text = match index {
                1 => "short",
                _ => LONG,
            };
            let text = Element::text(key.as_str(), text).style(Style::default().text_overflow(TextOverflow::Ellipsis));
            match index {
                SQUEEZED => text.layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(8.0),
                        height: Dimension::Px(20.0),
                    },
                    ..LayoutStyle::default()
                }),
                2 => with_tooltip(cx, &key, text, "its own"),
                _ => text,
            }
        };
        let list = |cx: &ViewCx| {
            virtual_list(cx, "names", "Names", 1000, 24.0)
                .height(200.0)
                .build(|index| name(cx, index))
        };
        match self.0 {
            Shape::List => list(cx),
            Shape::Pane => cx.scoped("left", list),
            Shape::PaneInPane => cx.scoped("outer", |cx| cx.scoped("left", list)),
            Shape::Grid => virtual_grid(cx, "names", "Names", 1000, 150.0, 24.0)
                .height(200.0)
                .build(|index| name(cx, index)),
        }
    }
}

/// The words of the hint that comes when the pointer rests on the text of item `index`.
fn hint_on(h: &mut Harness<Names>, index: usize) -> Option<String> {
    let scope = h.app().0.scope();
    let name = h.rect(&*format!("{scope}name-{index}")).expect("a name in sight");
    h.hover((name.x + 5.0, name.y + 5.0)).expect("it hears the pointer");
    h.advance(TOOLTIP_DELAY_MS);
    h.frame().expect("a frame");
    let hint = format!("{scope}name-{index}-tooltip-text");
    h.rect(&*hint).ok()?;
    h.text(&hint)
}

#[test]
fn a_cut_text_in_a_list_or_a_grid_has_a_hint_of_the_whole() {
    for shape in [Shape::List, Shape::Grid, Shape::Pane, Shape::PaneInPane] {
        let mut h = Harness::new(Names(shape)).size(320, 200);
        h.settle();
        let lints = h.design_lints(&DesignRules::desktop().with_advice()).unwrap();
        let told: Vec<_> = lints.iter().map(DesignLint::key).collect();
        assert_eq!(told, [format!("{}name-{SQUEEZED}", shape.scope())], "{lints:?}");
        assert_eq!(hint_on(&mut h, 0).as_deref(), Some(LONG));
        assert_eq!(hint_on(&mut h, 1), None, "all of it is shown");
        assert_eq!(hint_on(&mut h, 2).as_deref(), Some("its own"));
        h.assert_clean();
    }
}
