//! The data of the Misc Demos sections that is more than a flag: the tree, the boxes and the repaint ticks.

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
