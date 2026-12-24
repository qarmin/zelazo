//! The sections of the Misc Demos, and their data that is more than a flag: the tree, the boxes and the repaint ticks.

pub const SECTIONS: [Section; 13] = [
    Section::Label,
    Section::Widgets,
    Section::Layout,
    Section::Rotation,
    Section::Header,
    Section::Tree,
    Section::Checkboxes,
    Section::Columns,
    Section::Boxes,
    Section::Resize,
    Section::Icons,
    Section::Circles,
    Section::Repaint,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Label,
    Widgets,
    Layout,
    Rotation,
    Header,
    Tree,
    Checkboxes,
    Columns,
    Boxes,
    Resize,
    Icons,
    Circles,
    Repaint,
}

impl Section {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Widgets => "widgets",
            Self::Layout => "layout",
            Self::Rotation => "rotation",
            Self::Header => "header",
            Self::Tree => "tree",
            Self::Checkboxes => "checkboxes",
            Self::Columns => "columns",
            Self::Boxes => "boxes",
            Self::Resize => "resize",
            Self::Icons => "icons",
            Self::Circles => "circles",
            Self::Repaint => "repaint",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Label => "Label",
            Self::Widgets => "Misc widgets",
            Self::Layout => "Text layout",
            Self::Rotation => "Text rotation",
            Self::Header => "Custom Collapsing Header",
            Self::Tree => "Tree",
            Self::Checkboxes => "Checkboxes",
            Self::Columns => "Columns",
            Self::Boxes => "Test box rendering",
            Self::Resize => "Resize",
            Self::Icons => "Misc",
            Self::Circles => "Many circles of different sizes",
            Self::Repaint => "Repaint",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    pub open: bool,
    pub children: Vec<Self>,
}

impl Tree {
    pub fn demo() -> Self {
        let leaves = |count: usize| vec![Self::default(); count];
        Self {
            open: true,
            children: vec![
                Self {
                    children: leaves(4),
                    ..Self::default()
                },
                Self {
                    children: vec![
                        Self {
                            children: leaves(2),
                            ..Self::default()
                        };
                        3
                    ],
                    ..Self::default()
                },
            ],
        }
    }

    pub fn at(&mut self, path: &[usize]) -> Option<&mut Self> {
        path.iter().try_fold(self, |tree, &index| tree.children.get_mut(index))
    }
}

#[derive(Clone, Copy)]
pub struct BoxSettings {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub stroke: f32,
    pub count: usize,
}

#[derive(Clone, Copy)]
pub struct Repaint {
    pub ticks: u32,
    pub continuous: bool,
    pub after: bool,
    pub delay: f64,
    pub ticking: bool,
}

pub fn path_key(prefix: &str, path: &[usize]) -> String {
    path.iter()
        .fold(prefix.to_owned(), |key, index| format!("{key}-{index}"))
}
