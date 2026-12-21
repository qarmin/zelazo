//! The windows of the egui demo, one module each: its state, its messages and its view.

pub mod about;
pub mod modals;
pub mod panels;
pub mod password;
pub mod sliders;
pub mod table_demo;
pub mod text_edit;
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
}

impl Demo {
    pub const ALL: [Self; 8] = [
        Self::About,
        Self::Modals,
        Self::Panels,
        Self::Password,
        Self::Sliders,
        Self::Table,
        Self::TextEdit,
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
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|demo| demo.key() == key)
    }
}
