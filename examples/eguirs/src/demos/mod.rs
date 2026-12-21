//! The windows of the demo, one module each: its state, its messages and its view.

pub mod about;
pub mod band;
mod canvas;
pub mod code_example;
pub mod modals;
pub mod paint_bezier;
pub mod painting;
pub mod panels;
pub mod password;
pub mod popups;
pub mod scrolling;
pub mod sliders;
pub mod table_demo;
pub mod text_edit;
pub mod tooltips;
pub mod widget_gallery;

/// A demo of the list on the side; its key is the dock panel and the prefix of the keys inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demo {
    About,
    WidgetGallery,
    Sliders,
    TextEdit,
    Table,
    Modals,
    Panels,
    Password,
    Scrolling,
    Tooltips,
    CodeExample,
    Band,
    PaintBezier,
    Painting,
    Popups,
}

impl Demo {
    pub const ALL: [Self; 15] = [
        Self::About,
        Self::Band,
        Self::CodeExample,
        Self::Modals,
        Self::PaintBezier,
        Self::Painting,
        Self::Panels,
        Self::Password,
        Self::Popups,
        Self::Scrolling,
        Self::Sliders,
        Self::Table,
        Self::TextEdit,
        Self::Tooltips,
        Self::WidgetGallery,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::About => "about",
            Self::WidgetGallery => "widget-gallery",
            Self::Sliders => "sliders",
            Self::TextEdit => "text-edit",
            Self::Table => "table",
            Self::Modals => "modals",
            Self::Panels => "panels",
            Self::Password => "password",
            Self::Scrolling => "scrolling",
            Self::Tooltips => "tooltips",
            Self::CodeExample => "code-example",
            Self::Band => "band",
            Self::PaintBezier => "paint-bezier",
            Self::Painting => "painting",
            Self::Popups => "popups",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::About => "About zelazo",
            Self::WidgetGallery => "Widget Gallery",
            Self::Sliders => "Sliders",
            Self::TextEdit => "TextEdit",
            Self::Table => "Table",
            Self::Modals => "Modals",
            Self::Panels => "Panels",
            Self::Password => "Password",
            Self::Scrolling => "Scrolling",
            Self::Tooltips => "Tooltips",
            Self::CodeExample => "Code Example",
            Self::Band => "Band",
            Self::PaintBezier => "Paint Bezier",
            Self::Painting => "Painting",
            Self::Popups => "Popups",
        }
    }

    /// How wide the demo's window opens.
    pub const fn width(self) -> f32 {
        match self {
            Self::About => 380.0,
            Self::Band | Self::PaintBezier | Self::Painting => 520.0,
            Self::Popups => 480.0,
            Self::CodeExample => 460.0,
            Self::Modals | Self::Password | Self::Tooltips | Self::Scrolling => 360.0,
            Self::Panels | Self::TextEdit => 440.0,
            Self::Sliders => 420.0,
            Self::Table => 640.0,
            Self::WidgetGallery => 580.0,
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|demo| demo.key() == key)
    }
}
