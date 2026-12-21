//! The windows of the egui demo, one module each: its state, its messages and its view.

pub mod about;
pub mod code_example;
pub mod modals;
pub mod panels;
pub mod password;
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
}

impl Demo {
    pub const ALL: [Self; 11] = [
        Self::About,
        Self::CodeExample,
        Self::Modals,
        Self::Panels,
        Self::Password,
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
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::About => "About egui",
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
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|demo| demo.key() == key)
    }
}
