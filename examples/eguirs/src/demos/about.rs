use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{Span, column, heading, label, muted, rich_text};

const LINKS: [&str; 3] = ["README.md", "docs/DECISIONS.md", "docs/ARCHITECTURE.md"];

const BUTTON_EXAMPLE: &str = "button(cx, \"save\", \"Save\").on_press(Msg::Save)";

pub fn view<Msg: Clone + 'static>(cx: &ViewCx) -> Element<Msg> {
    let mut links = vec![heading("about-links", "Links")];
    links.extend(
        LINKS
            .iter()
            .enumerate()
            .map(|(index, text)| rich_text(cx, &format!("about-link-{index}"), &[Span::code(*text)])),
    );
    column(
        cx,
        "about",
        Space::Md,
        [
            heading("about-title", "zelazo"),
            label(
                "about-intro",
                "zelazo is a GUI framework written in Rust. It runs natively on Linux, macOS, Windows and Android, and in a browser page it is compiled to WebAssembly and drawn into one canvas by the CPU renderer or by wgpu on WebGL 2 or WebGPU. There is no DOM, HTML, JS or CSS: just Rust.",
            ),
            label("about-easy", "zelazo is made to be tested and driven by a program: every node has a key, and a running app speaks JSON-RPC."),
            label("about-button", "This is how you create a button in zelazo:"),
            rich_text(cx, "about-code", &[Span::code(BUTTON_EXAMPLE)]),
            label(
                "about-immediate",
                "The view is a function of the state; a press becomes a message, and update changes the state. Read more in docs/DECISIONS.md.",
            ),
        ],
    )
    .with_children(links)
    .child(muted(
        "about-sponsor",
        "This demo rebuilds the one of egui.rs on zelazo widgets, to compare the two.",
    ))
}
