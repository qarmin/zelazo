use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_ir::{
    Align, CheckState, Dimension, Edges, FlexDirection, Justify, LayoutStyle, Node, NodeKey, Role,
    tokens::{color, radius},
};
use zelazo_text_core::{Editor, MOST_FOUND};

use crate::{
    button::button,
    ext::ElementExt,
    find_state::{FindInput, FindState},
    icons::{Glyph, glyph},
    input_group::input_group,
    style::boxed,
    text_input::text_input,
    tooltip::with_tooltip,
};

const ICON: f32 = 16.0;
const FIELD_CHARS: u32 = 24;

/// The words of a [`find_bar`], for a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindLabels {
    pub find: String,
    pub replace: String,
    pub match_case: String,
    pub whole_word: String,
    pub previous: String,
    pub next: String,
    pub close: String,
    pub replace_one: String,
    pub replace_all: String,
    pub no_matches: String,
    /// Between which match is selected and how many there are, `3 of 17`.
    pub of: String,
}

impl Default for FindLabels {
    fn default() -> Self {
        let own = str::to_owned;
        Self {
            find: own("Find"),
            replace: own("Replace with"),
            match_case: own("Match case"),
            whole_word: own("Whole words"),
            previous: own("Previous match"),
            next: own("Next match"),
            close: own("Close"),
            replace_one: own("Replace"),
            replace_all: own("Replace all"),
            no_matches: own("No matches"),
            of: own("of"),
        }
    }
}

/// The bar that looks for text in a [`code_editor`](crate::code_editor()), `None` while it is closed: a field with
/// how many places were found, case and whole words, the match before and after, and a row for replacing. The field
/// takes the focus when the bar is asked for; Enter goes to the next match, Shift+Enter to the one before, Enter in the field of the new text replaces the match, Escape closes.
/// The application puts it above its editor or over a corner of it, and gives the editor the matches to mark
/// (`CodeEditor::matches`).
pub fn find_bar<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    find: &FindState,
    editor: &Editor,
    on_input: impl Fn(FindInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    find_bar_labeled(cx, key, find, editor, &FindLabels::default(), on_input)
}

/// [`find_bar`] in the words of another language.
pub fn find_bar_labeled<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    find: &FindState,
    editor: &Editor,
    labels: &FindLabels,
    on_input: impl Fn(FindInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    if !find.open {
        return None;
    }
    let bar = Bar {
        cx,
        key,
        find,
        labels,
        count: editor.find(&find.query).len(),
        on_input: Arc::new(on_input),
    };
    let close = bar.send(FindInput::Close);
    let rows = [
        Some(bar.find_row(find.current(editor))),
        find.replacing.then(|| bar.replace_row()),
    ];
    Some(
        Element::new(key, Role::Group)
            .named(labels.find.clone())
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Sm),
                padding: Edges::all(cx.space(Space::Sm)),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::MD))
            .on_key(move |key, _| (key == Key::Escape).then(|| close.clone()))
            .with_children(rows.into_iter().flatten()),
    )
}

/// As wide as its text asks for where there is room, and narrower where there is not.
fn narrowing(mut node: Node) -> Node {
    if let Dimension::Px(_) = node.layout.min_size.width {
        node.layout.size.width = node.layout.min_size.width;
    }
    node.layout.min_size.width = Dimension::Px(0.0);
    node
}

struct Bar<'a, Msg> {
    cx: &'a ViewCx,
    key: &'a str,
    find: &'a FindState,
    labels: &'a FindLabels,
    count: usize,
    on_input: Arc<dyn Fn(FindInput) -> Msg + Send + Sync>,
}

impl<Msg: Clone + Send + Sync + 'static> Bar<'_, Msg> {
    fn send(&self, input: FindInput) -> Msg {
        (self.on_input)(input)
    }

    fn part(&self, name: &str) -> NodeKey {
        NodeKey::joined(self.key, name)
    }

    fn row(&self, name: &str, children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
        Element::container(self.part(name))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                align_items: Align::Center,
                gap: self.cx.space(Space::Xs),
                ..LayoutStyle::default()
            })
            .with_children(children)
    }

    /// A field and its buttons: in one row, or where that is too wide, the buttons together under the field.
    fn field_row(
        &self,
        names: [&str; 2],
        field: Element<Msg>,
        buttons: impl IntoIterator<Item = Element<Msg>>,
    ) -> Element<Msg> {
        let [row, side] = names;
        self.row(row, [field, self.row(side, buttons)]).map_node(|mut node| {
            node.layout.wrap = true;
            node.layout.justify = Justify::End;
            node
        })
    }

    fn find_row(&self, current: Option<usize>) -> Element<Msg> {
        let key = self.part("-text");
        self.cx.focus_on_request(key.as_str(), self.find.asked());
        self.cx.select_on_request(key.as_str(), self.find.asked());
        let on_input = Arc::clone(&self.on_input);
        let (next, previous) = (self.send(FindInput::Next), self.send(FindInput::Previous));
        let field = text_input(
            self.cx,
            key.as_str(),
            self.labels.find.clone(),
            self.find.query.text.clone(),
        )
        .placeholder(self.labels.find.clone())
        .width_chars(FIELD_CHARS)
        .invalid(self.count == 0 && !self.find.query.text.is_empty())
        .build()
        .on_input(move |text| on_input(FindInput::Text(text)))
        .on_key(move |key, modifiers| match key {
            Key::Enter if modifiers == Modifiers::NONE => Some(next.clone()),
            Key::Enter if modifiers.shift => Some(previous.clone()),
            _ => None,
        });
        let field = input_group(self.cx, field)
            .suffix(self.standing(current))
            .build()
            .map_node(narrowing)
            .grow();
        let query = &self.find.query;
        self.field_row(
            ["-row", "-buttons"],
            field,
            [
                self.toggle(
                    "-case",
                    "Aa",
                    &self.labels.match_case,
                    query.match_case,
                    FindInput::MatchCase,
                ),
                self.toggle(
                    "-word",
                    "ab",
                    &self.labels.whole_word,
                    query.whole_word,
                    FindInput::WholeWord,
                ),
                self.icon(
                    "-previous",
                    Glyph::ChevronUp,
                    &self.labels.previous,
                    FindInput::Previous,
                    self.count == 0,
                ),
                self.icon(
                    "-next",
                    Glyph::ChevronDown,
                    &self.labels.next,
                    FindInput::Next,
                    self.count == 0,
                ),
                self.icon("-close", Glyph::Close, &self.labels.close, FindInput::Close, false),
            ],
        )
    }

    fn replace_row(&self) -> Element<Msg> {
        let key = self.part("-replacement");
        let on_input = Arc::clone(&self.on_input);
        let replace = self.send(FindInput::Replace);
        let label = self.labels.replace.clone();
        let field = text_input(self.cx, key.as_str(), label.clone(), self.find.replacement.clone())
            .placeholder(label)
            .width_chars(FIELD_CHARS)
            .build()
            .map_node(narrowing)
            .on_input(move |text| on_input(FindInput::Replacement(text)))
            .on_key(move |key, modifiers| (key == Key::Enter && modifiers == Modifiers::NONE).then(|| replace.clone()))
            .grow();
        let act = |name: &str, label: &str, input: FindInput| {
            button(self.cx, self.part(name), label)
                .secondary()
                .disabled(self.count == 0)
                .on_press(self.send(input))
        };
        self.field_row(
            ["-replace-row", "-replace-buttons"],
            field,
            [
                act("-replace", &self.labels.replace_one, FindInput::Replace),
                act("-replace-all", &self.labels.replace_all, FindInput::ReplaceAll),
            ],
        )
    }

    /// `3 of 17`, or only how many while none of them is selected.
    fn standing(&self, current: Option<usize>) -> String {
        let count = match self.count {
            MOST_FOUND => format!("{MOST_FOUND}+"),
            count => count.to_string(),
        };
        match (current, self.count) {
            _ if self.find.query.text.is_empty() => String::new(),
            (_, 0) => self.labels.no_matches.clone(),
            (Some(current), _) => format!("{} {} {count}", current + 1, self.labels.of),
            (None, _) => count,
        }
    }

    fn toggle(&self, name: &str, sign: &str, label: &str, on: bool, input: fn(bool) -> FindInput) -> Element<Msg> {
        let sign = button(self.cx, self.part(name), sign);
        let sign = if on { sign.primary() } else { sign.ghost() };
        let sign = sign
            .on_press(self.send(input(!on)))
            .named(label.to_owned())
            .map_node(|mut node| {
                node.state.checked = Some(if on { CheckState::On } else { CheckState::Off });
                node
            });
        with_tooltip(self.cx, self.part(name).as_str(), sign, label.to_owned())
    }

    fn icon(&self, name: &str, icon: Glyph, label: &str, input: FindInput, disabled: bool) -> Element<Msg> {
        let key = self.part(name);
        let picture = glyph(NodeKey::joined(key.as_str(), "-icon").as_str(), icon, ICON);
        let icon = button(self.cx, key, label)
            .ghost()
            .disabled(disabled)
            .icon_only(picture)
            .on_press(self.send(input));
        with_tooltip(self.cx, self.part(name).as_str(), icon, label.to_owned())
    }
}
