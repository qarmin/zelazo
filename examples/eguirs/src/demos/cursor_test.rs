use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::Cursor;
use zelazo_widgets::{button, column, heading};

pub const CURSORS: [(&str, Cursor); 19] = [
    ("Arrow", Cursor::Arrow),
    ("Text", Cursor::Text),
    ("Pointer", Cursor::Pointer),
    ("Move", Cursor::Move),
    ("Grab", Cursor::Grab),
    ("Grabbing", Cursor::Grabbing),
    ("ColResize", Cursor::ColResize),
    ("RowResize", Cursor::RowResize),
    ("NotAllowed", Cursor::NotAllowed),
    ("Crosshair", Cursor::Crosshair),
    ("Wait", Cursor::Wait),
    ("Progress", Cursor::Progress),
    ("Help", Cursor::Help),
    ("Copy", Cursor::Copy),
    ("Alias", Cursor::Alias),
    ("ZoomIn", Cursor::ZoomIn),
    ("ZoomOut", Cursor::ZoomOut),
    ("None", Cursor::Hidden),
    ("Default", Cursor::Arrow),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Pressed,
}

pub fn view(cx: &ViewCx) -> Element<Msg> {
    let buttons = CURSORS.iter().enumerate().map(|(index, (name, cursor))| {
        button(cx, format!("cursor-{index}"), *name)
            .on_press(Msg::Pressed)
            .cursor(*cursor)
    });
    column(
        cx,
        "cursor-test",
        Space::Xs,
        [heading("cursor-title", "Hover to switch cursor icon:")]
            .into_iter()
            .chain(buttons),
    )
}
