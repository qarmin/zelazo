//! The keyboard shortcuts of an application to read, by the parts of it they belong to.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, NodeKey, Role, Style, tokens::typography};

use crate::{key_caps::key_caps, palette_state::Command, style::token};

/// A section is at least this wide; as many stand side by side as fit.
const SECTION_WIDTH: f32 = 240.0;
/// Wider, and the keys stand too far from their words.
const WIDEST_SECTION: f32 = 280.0;
const ROW_HEIGHT: f32 = 28.0;

/// The commands that have a shortcut, each with its keys, in a section for every [`Command::group`] in the order the
/// groups first come in; what an application shows in a dialog under F1 or Ctrl+?. The same table feeds
/// [`command_palette`](fn@crate::command_palette) and [`command_for`](crate::command_for), so the list cannot tell of a
/// shortcut that does nothing. The keys are `<key>-row-<place>` for a command by its place in `commands`. It is as high
/// as its rows: for more than a window holds, put it in a box that scrolls.
pub fn shortcut_list<Msg>(cx: &ViewCx, key: &str, name: impl Into<String>, commands: &[Command]) -> Element<Msg> {
    let sections = sections(commands).into_iter().enumerate();
    Element::new(key, Role::Group)
        .named(name.into())
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            wrap: true,
            align_items: Align::Start,
            gap: cx.space(Space::Lg),
            ..LayoutStyle::default()
        })
        .with_children(sections.map(|(index, (group, rows))| section(cx, (key, index), group, rows)))
}

type Section<'a> = (&'a str, Vec<(usize, &'a Command)>);

fn sections(commands: &[Command]) -> Vec<Section<'_>> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    for (place, command) in commands
        .iter()
        .enumerate()
        .filter(|(_, command)| command.chord.is_some())
    {
        let group = command.group.as_str();
        match sections.iter_mut().find(|(known, _)| *known == group) {
            Some((_, rows)) => rows.push((place, command)),
            None => sections.push((group, vec![(place, command)])),
        }
    }
    sections
}

fn section<Msg>(cx: &ViewCx, (list, index): (&str, usize), group: &str, rows: Vec<(usize, &Command)>) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{list}-section-{index}"));
    let title = (!group.is_empty()).then(|| {
        Element::text(NodeKey::joined(key.as_str(), "-title"), group.to_owned()).style(Style {
            typography: Some(token(typography::STRONG)),
            ..Style::default()
        })
    });
    let rows = rows.into_iter().filter_map(|(place, command)| {
        let chord = command.chord?;
        let key = NodeKey::formatted(format_args!("{list}-row-{place}"));
        let part = |name: &str| NodeKey::joined(key.as_str(), name);
        let label = Element::text(part("-label"), command.label.clone()).grow();
        let keys = key_caps(cx, part("-keys").as_str(), chord);
        let mut layout = LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            gap: cx.space(Space::Md),
            ..LayoutStyle::default()
        };
        layout.min_size.height = Dimension::Px(cx.line_box(ROW_HEIGHT));
        Some(
            Element::new(key.clone(), Role::ListItem)
                .named(format!("{}, {}", command.label, chord.label()))
                .layout(layout)
                .child(label)
                .child(keys),
        )
    });
    let mut layout = LayoutStyle {
        direction: FlexDirection::Column,
        gap: cx.space(Space::Xs),
        grow: 1.0,
        basis: Dimension::Px(cx.beside_text(SECTION_WIDTH)),
        ..LayoutStyle::default()
    };
    layout.max_size.width = Dimension::Px(cx.beside_text(WIDEST_SECTION));
    Element::new(key, Role::List)
        .named(group.to_owned())
        .layout(layout)
        .with_children(title)
        .with_children(rows)
}

#[cfg(test)]
mod tests {
    use zelazo_app::{Key, KeyChord, Modifiers};

    use super::*;

    fn command(label: &str, group: &str, key: Option<char>) -> Command {
        let command = Command::new(label).group(group);
        match key {
            Some(key) => command.chord(KeyChord::new(Key::Char(key), Modifiers::CTRL)),
            None => command,
        }
    }

    #[test]
    fn commands_with_keys_are_gathered_by_group_in_their_order() {
        let commands = [
            command("Open", "File", Some('o')),
            command("Copy", "Edit", Some('c')),
            command("Export", "Print", None),
            command("Save", "File", Some('s')),
        ];
        let found: Vec<(&str, Vec<usize>)> = sections(&commands)
            .into_iter()
            .map(|(group, rows)| (group, rows.into_iter().map(|(place, _)| place).collect()))
            .collect();
        assert_eq!(found, [("File", vec![0, 3]), ("Edit", vec![1])]);
    }

    #[test]
    fn a_reader_hears_the_command_with_its_keys_and_no_empty_title_stands() {
        let node = shortcut_list::<()>(&ViewCx::default(), "s", "Shortcuts", &[command("Open", "", Some('o'))])
            .build()
            .node;
        let row = node.find(&NodeKey::new("s-row-0")).unwrap();
        assert_eq!(row.name, Some("Open, Ctrl+O".into()));
        assert!(node.find(&NodeKey::new("s-section-0-title")).is_none());
    }
}
