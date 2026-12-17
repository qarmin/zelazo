//! The deepest tree the IR allows, built, laid out, painted, clicked and typed into on a thread with the stack of a
//! Windows main thread (1 MiB, where Linux gives 8): a window runs its application there, so a debug build must not
//! overflow it. Slint and egui applications have hit exactly this. Measured on Windows in a debug build: 512 KiB is
//! enough and 256 KiB overflows, so the framework leaves an application at least half of that stack.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Edges, LayoutStyle};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, text_input};

const WINDOWS_MAIN_STACK: usize = 1024 * 1024;
/// `zelazo_ir::MAX_DEPTH` less the root, the window and the leaves the widgets add under the innermost container.
const NESTED: usize = zelazo_ir::MAX_DEPTH - 6;

#[derive(Default)]
struct Deep {
    pressed: u32,
    typed: String,
}

#[derive(Clone, Debug)]
enum Msg {
    Pressed,
    Typed(String),
}

impl App for Deep {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Pressed => self.pressed += 1,
            Msg::Typed(text) => self.typed = text,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut inner = Element::container("level-0")
            .child(button(cx, "press", format!("pressed {}", self.pressed)).on_press(Msg::Pressed))
            .child(
                text_input(cx, "field", "Field", self.typed.clone())
                    .build()
                    .on_input(Msg::Typed),
            );
        for level in 1..NESTED {
            inner = Element::container(format!("level-{level}"))
                .layout(LayoutStyle {
                    padding: Edges::all(1.0),
                    ..LayoutStyle::default()
                })
                .child(inner);
        }
        inner
    }
}

#[test]
fn the_deepest_tree_fits_the_stack_of_a_windows_main_thread() {
    let run = std::thread::Builder::new()
        .stack_size(WINDOWS_MAIN_STACK)
        .spawn(|| {
            let mut h = Harness::new(Deep::default()).size(400, 300);
            h.frame().unwrap();
            h.click("press").unwrap();
            h.type_text("field", "deep").unwrap();
            h.frame().unwrap();
            let tree = h.tree().unwrap();
            assert!(tree.nodes.iter().any(|node| node.key.as_str() == "level-0"));
            assert_eq!((h.app().pressed, h.app().typed.as_str()), (1, "deep"));
            h.png().unwrap().len()
        })
        .unwrap();
    assert!(run.join().expect("no stack overflow") > 0);
}
