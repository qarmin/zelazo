pub mod app;
pub mod editor;
pub mod form;
pub mod gallery;
pub mod list;
pub mod probe;
pub mod ui_scene;
pub mod video;

// This container only has URW fonts and cosmic-text cannot resolve the generic sans-serif/monospace families to them.
pub const SANS: iced::Font = iced::Font::with_name("Nimbus Sans");
pub const MONO: iced::Font = iced::Font::with_name("Nimbus Mono PS");
