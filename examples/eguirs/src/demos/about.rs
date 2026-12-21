use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{Span, column, heading, label, muted, rich_text};

const LINKS: [(&str, &str); 3] = [
    ("github.com/emilk/egui", "https://github.com/emilk/egui"),
    (
        "@ernerfeldt.bsky.social",
        "https://bsky.app/profile/ernerfeldt.bsky.social",
    ),
    ("egui documentation", "https://docs.rs/egui/"),
];

const BUTTON_EXAMPLE: &str = "if ui.button(\"Save\").clicked() {\n    my_state.save();\n}";

pub fn view<Msg: Clone + 'static>(cx: &ViewCx) -> Element<Msg> {
    let mut links = vec![heading("about-links", "Links")];
    links.extend(
        LINKS
            .iter()
            .enumerate()
            .map(|(index, (text, _))| rich_text(cx, &format!("about-link-{index}"), &[Span::code(*text)])),
    );
    column(
        cx,
        "about",
        Space::Md,
        [
            heading("about-title", "egui"),
            label(
                "about-intro",
                "egui is an immediate mode GUI library written in Rust. egui runs natively on Linux, macOS and Windows, and on the web it is compiled to WebAssembly and rendered with WebGL or WebGPU.",
            ),
            label("about-easy", "egui is easy to use, portable, and fast."),
            label("about-button", "This is how you create a button in egui:"),
            rich_text(cx, "about-code", &[Span::code(BUTTON_EXAMPLE)]),
            label(
                "about-immediate",
                "There are no callbacks or messages, and no button state to store. Read more about immediate mode at github.com/emilk/egui#why-immediate-mode.",
            ),
        ],
    )
    .with_children(links)
    .child(muted(
        "about-sponsor",
        "egui development is sponsored by Rerun.io, a startup building a data platform for robotics.",
    ))
}
