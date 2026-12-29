//! `rich_text`: words of several looks that flow as one text.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{DesignRules, Harness};
use zelazo_widgets::{Span, rich_text};

const ADDRESS: &str = "https://example.org/a/very/long/address/without/any/place/to/break/because/it/is/one/word?and=nothing&breaks=1234567890123456789012345678901234567890";

struct Page;

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let spans = [Span::plain("see "), Span::link(ADDRESS, ()), Span::plain(", or ask")];
        Element::container("root").child(
            Element::container("column")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(200.0),
                        height: Dimension::Auto,
                    },
                    ..LayoutStyle::default()
                })
                .child(rich_text(cx, "said", &spans)),
        )
    }
}

#[test]
fn a_word_longer_than_the_line_breaks_inside_it() {
    let mut ui = Harness::new(Page).size(400, 300);
    ui.assert_clean();
    assert_eq!(ui.design_lints(&DesignRules::desktop()).unwrap(), []);
    let (see, address, or) = (
        ui.rect("said-0").unwrap(),
        ui.rect("said-1").unwrap(),
        ui.rect("said-2").unwrap(),
    );
    assert!(
        address.y >= see.y + see.height - 1.0,
        "it starts on its own line: {address:?}"
    );
    assert!(
        address.width <= 200.0 && address.height > 2.0 * see.height,
        "{address:?}"
    );
    assert!(
        or.y >= address.y + address.height - 1.0,
        "the text goes on below it: {or:?}"
    );
}
