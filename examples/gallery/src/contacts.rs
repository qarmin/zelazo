//! A list in groups: the letter of the names at its top stays there until the next one pushes it out.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::Role;
use zelazo_widgets::{StickyRows, group_box, label, muted, row, virtual_list};

use crate::Msg;

const HEIGHT: f32 = 192.0;
const ROW_HEIGHT: f32 = 32.0;
const NAMES: [&str; 24] = [
    "Ada", "Adrian", "Agnes", "Alan", "Alice", "Anton", "Barbara", "Basil", "Beata", "Boris", "Celia", "Clara",
    "Conrad", "Daria", "Dennis", "Dorothy", "Edsger", "Elena", "Emil", "Ewa", "Felix", "Frances", "Grace", "Grete",
];

#[derive(Clone, Copy, Debug)]
enum Row {
    Letter(char),
    Person(&'static str),
}

#[derive(Clone, Debug)]
pub struct Contacts {
    rows: Vec<Row>,
    letters: StickyRows,
}

impl Default for Contacts {
    fn default() -> Self {
        let mut rows = Vec::new();
        let mut letters = Vec::new();
        let mut last = None;
        for name in NAMES {
            let letter = name.chars().next();
            if let Some(letter) = letter.filter(|_| letter != last) {
                letters.push(rows.len());
                rows.push(Row::Letter(letter));
            }
            last = letter;
            rows.push(Row::Person(name));
        }
        Self {
            rows,
            letters: StickyRows::new(letters),
        }
    }
}

impl Contacts {
    pub(crate) fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "contacts", "Contacts", self.rows.len(), cx.line_box(ROW_HEIGHT))
            .height(HEIGHT)
            .sticky_rows(&self.letters)
            .build(|index| {
                let (key, text) = (format!("contact-{index}"), format!("contact-text-{index}"));
                let (content, role) = match self.rows.get(index) {
                    Some(Row::Letter(letter)) => (muted(&text, letter.to_string()), Role::Heading),
                    Some(Row::Person(name)) => (label(&text, *name), Role::ListItem),
                    None => (label(&text, ""), Role::ListItem),
                };
                row(cx, &key, Space::Sm, [content]).role(role).map_node(|mut node| {
                    node.layout.grow = 1.0;
                    node.layout.padding.left = cx.space(Space::Sm);
                    node
                })
            });
        group_box(cx, "contacts-box", "Titles that stay", [list])
    }
}
