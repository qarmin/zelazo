//! The windows of the egui demo, one module each: its state, its messages and its view.

pub mod about;
pub mod sliders;
pub mod text_edit;
pub mod widget_gallery;

/// A demo of the list on the side; its key is the dock panel and the prefix of the keys inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demo {
    About,
    WidgetGallery,
    Sliders,
    TextEdit,
}

impl Demo {
    pub const ALL: [Self; 4] = [Self::About, Self::WidgetGallery, Self::Sliders, Self::TextEdit];

    pub const fn key(self) -> &'static str {
        match self {
            Self::About => "about",
            Self::WidgetGallery => "widget-gallery",
            Self::Sliders => "sliders",
            Self::TextEdit => "text-edit",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::About => "About egui",
            Self::WidgetGallery => "Widget Gallery",
            Self::Sliders => "Sliders",
            Self::TextEdit => "TextEdit",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|demo| demo.key() == key)
    }
}
