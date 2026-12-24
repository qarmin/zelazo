//! The windows of the demo, one module each: its state, its messages and its view.

pub mod about;
pub mod band;
mod canvas;
pub mod clipboard_test;
pub mod code_example;
pub mod completion;
pub mod cursor_test;
pub mod dancing_strings;
pub mod drag_and_drop;
pub mod font_book;
pub mod frame_demo;
pub mod grid_test;
pub mod highlighting;
pub mod input_history;
pub mod interactive_container;
pub mod layout_test;
pub mod misc;
mod misc_parts;
mod misc_text;
pub mod modals;
pub mod multi_touch;
pub mod paint_bezier;
pub mod painting;
pub mod panels;
pub mod password;
pub mod popups;
pub mod scene;
pub mod scrolling;
pub mod sliders;
pub mod strip;
pub mod table_demo;
pub mod text_edit;
pub mod text_layout;
pub mod tooltips;
pub mod undo_redo;
pub mod widget_gallery;
pub mod window_options;
pub mod window_resize;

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
    DancingStrings,
    DragAndDrop,
    Frame,
    UndoRedo,
    Completion,
    InteractiveContainer,
    Highlighting,
    TextLayout,
    FontBook,
    Strip,
    Scene,
    MultiTouch,
    Misc,
    WindowOptions,
    WindowResize,
    ClipboardTest,
    CursorTest,
    GridTest,
    LayoutTest,
    InputHistory,
}

impl Demo {
    pub const ALL: [Self; 35] = [
        Self::About,
        Self::Band,
        Self::CodeExample,
        Self::Completion,
        Self::DancingStrings,
        Self::DragAndDrop,
        Self::FontBook,
        Self::Frame,
        Self::Highlighting,
        Self::InteractiveContainer,
        Self::Misc,
        Self::Modals,
        Self::MultiTouch,
        Self::PaintBezier,
        Self::Painting,
        Self::Panels,
        Self::Password,
        Self::Popups,
        Self::Scene,
        Self::Scrolling,
        Self::Sliders,
        Self::Strip,
        Self::Table,
        Self::TextEdit,
        Self::TextLayout,
        Self::Tooltips,
        Self::UndoRedo,
        Self::WidgetGallery,
        Self::WindowOptions,
        Self::WindowResize,
        Self::ClipboardTest,
        Self::CursorTest,
        Self::GridTest,
        Self::LayoutTest,
        Self::InputHistory,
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
            Self::DancingStrings => "dancing-strings",
            Self::DragAndDrop => "drag-and-drop",
            Self::Frame => "frame",
            Self::FontBook => "font-book",
            Self::Strip => "strip",
            Self::Scene => "scene",
            Self::Misc => "misc",
            Self::WindowOptions => "window-options",
            Self::WindowResize => "window-resize",
            Self::ClipboardTest => "clipboard-test",
            Self::CursorTest => "cursor-test",
            Self::GridTest => "grid-test",
            Self::LayoutTest => "layout-test",
            Self::InputHistory => "input-history",
            Self::MultiTouch => "multi-touch",
            Self::Highlighting => "highlighting",
            Self::TextLayout => "text-layout",
            Self::UndoRedo => "undo-redo",
            Self::Completion => "completion",
            Self::InteractiveContainer => "interactive-container",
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
            Self::DancingStrings => "Dancing Strings",
            Self::DragAndDrop => "Drag and Drop",
            Self::Frame => "Frame",
            Self::FontBook => "Font Book",
            Self::Strip => "Strip",
            Self::Scene => "Scene",
            Self::Misc => "Misc Demos",
            Self::WindowOptions => "Window Options",
            Self::WindowResize => "Window Resize",
            Self::ClipboardTest => "Clipboard Test",
            Self::CursorTest => "Cursor Test",
            Self::GridTest => "Grid Test",
            Self::LayoutTest => "Layout Test",
            Self::InputHistory => "Input Event History",
            Self::MultiTouch => "Multi Touch",
            Self::Highlighting => "Highlighting",
            Self::TextLayout => "Text Layout",
            Self::UndoRedo => "Undo Redo",
            Self::Completion => "Completion",
            Self::InteractiveContainer => "Interactive Container",
        }
    }

    /// How wide the demo's window opens.
    pub const fn width(self) -> f32 {
        match self {
            Self::About => 380.0,
            Self::Band | Self::PaintBezier => 520.0,
            Self::Painting | Self::LayoutTest => 620.0,
            Self::Popups | Self::DancingStrings | Self::DragAndDrop => 480.0,
            Self::WindowResize
            | Self::WindowOptions
            | Self::InputHistory
            | Self::GridTest
            | Self::ClipboardTest
            | Self::CursorTest
            | Self::Misc
            | Self::Scene
            | Self::MultiTouch
            | Self::FontBook
            | Self::Strip
            | Self::Highlighting
            | Self::TextLayout
            | Self::Frame
            | Self::UndoRedo
            | Self::Completion
            | Self::InteractiveContainer
            | Self::Sliders => 420.0,
            Self::CodeExample => 460.0,
            Self::Modals | Self::Password | Self::Tooltips | Self::Scrolling => 360.0,
            Self::Panels | Self::TextEdit => 440.0,
            Self::Table => 640.0,
            Self::WidgetGallery => 580.0,
        }
    }

    /// The demos of the "Tests" group at the end of the list, which check the framework rather than show it.
    pub const fn is_test(self) -> bool {
        matches!(
            self,
            Self::ClipboardTest | Self::CursorTest | Self::GridTest | Self::LayoutTest
        )
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|demo| demo.key() == key)
    }
}
