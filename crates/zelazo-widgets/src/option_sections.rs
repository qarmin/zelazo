//! Options of a list of choices in sections, each under a title that is no option itself.

use zelazo_app::Element;
use zelazo_ir::{
    LayoutStyle, NodeKey, Style,
    tokens::{color, typography},
};

use crate::style::token;

/// The options from `first` up to the next section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Section {
    pub title: String,
    pub first: usize,
}

/// Options in sections, as the `optgroup` of HTML has them, for [`dropdown_in_sections`](crate::dropdown_in_sections)
/// and [`ComboOptions::in_sections`](crate::ComboOptions::in_sections). The options are counted through all sections, and
/// that number is what the widgets pick. A section with an empty title is only set apart from the one before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionSections {
    pub(crate) labels: Vec<String>,
    pub(crate) sections: Vec<Section>,
}

impl OptionSections {
    /// The title of each section with its options.
    pub fn new<Title, Options>(sections: impl IntoIterator<Item = (Title, Options)>) -> Self
    where
        Title: Into<String>,
        Options: IntoIterator<Item: Into<String>>,
    {
        let mut all = Self::default();
        for (title, options) in sections {
            all.sections.push(Section {
                title: title.into(),
                first: all.labels.len(),
            });
            all.labels.extend(options.into_iter().map(Into::into));
        }
        all
    }

    /// The options of all sections, which `apply` of a [`DropdownState`](crate::DropdownState) wants.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }
}

/// A row of a list of options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionRow {
    /// The title of this section.
    Title(usize),
    Option(usize),
}

/// The section `option` is in.
pub(crate) fn section_of(sections: &[Section], option: usize) -> Option<usize> {
    sections
        .partition_point(|section| section.first <= option)
        .checked_sub(1)
}

/// The rows of a list that shows `options` in this order: a title goes before the first option of its section.
pub(crate) fn option_rows(sections: &[Section], options: impl IntoIterator<Item = usize>) -> Vec<OptionRow> {
    let mut rows = Vec::new();
    let mut under = None;
    for option in options {
        let section = section_of(sections, option);
        if section != under {
            under = section;
            let titled = |&section: &usize| !rows.is_empty() || has_title(sections, section);
            rows.extend(section.filter(titled).map(OptionRow::Title));
        }
        rows.push(OptionRow::Option(option));
    }
    rows
}

fn has_title(sections: &[Section], section: usize) -> bool {
    sections.get(section).is_some_and(|section| !section.title.is_empty())
}

/// The first row and the number of rows to bring into view for `option`: its own, with the title right above it where
/// `room` holds both.
pub(crate) fn rows_to_reveal(rows: &[OptionRow], option: usize, room: f32) -> Option<(usize, usize)> {
    let row = rows.iter().position(|row| *row == OptionRow::Option(option))?;
    let titled = row.checked_sub(1).filter(|&above| {
        let above = rows.get(above);
        room >= 2.0 && matches!(above, Some(OptionRow::Title(_)))
    });
    Some(titled.map_or((row, 1), |title| (title, 2)))
}

/// The title of `section` in the list of the widget `key`, laid out as a row with an option.
pub(crate) fn title_row<Msg>(key: &str, sections: &[Section], section: usize, layout: LayoutStyle) -> Element<Msg> {
    let title = sections.get(section).map_or_default(|section| section.title.clone());
    let row = Element::container(NodeKey::formatted(format_args!("{key}-section-{section}"))).layout(layout);
    if title.is_empty() {
        return row;
    }
    let text = Element::text(NodeKey::formatted(format_args!("{key}-section-{section}-title")), title);
    row.child(text.ellipsis().style(Style {
        typography: Some(token(typography::CAPTION)),
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        ..Style::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        OptionRow::{Option as Choice, Title},
        *,
    };

    fn sections() -> OptionSections {
        OptionSections::new([
            ("", vec!["Any"]),
            ("Citrus", vec!["Lemon", "Orange"]),
            ("Nothing here", vec![]),
            ("", vec!["Other"]),
        ])
    }

    #[test]
    fn a_title_stands_over_the_first_option_shown_of_its_section() {
        let all = sections();
        assert_eq!(all.labels(), ["Any", "Lemon", "Orange", "Other"]);
        let rows = |shown: &[usize]| option_rows(&all.sections, shown.iter().copied());
        assert_eq!(
            rows(&[0, 1, 2, 3]),
            [Choice(0), Title(1), Choice(1), Choice(2), Title(3), Choice(3)]
        );
        assert_eq!(rows(&[2]), [Title(1), Choice(2)]);
        assert_eq!(option_rows(&[], 0..2), [Choice(0), Choice(1)]);
    }

    #[test]
    fn the_title_right_above_an_option_is_brought_into_view_with_it() {
        let rows = option_rows(&sections().sections, 0..4);
        let reveal = |option, room| rows_to_reveal(&rows, option, room);
        assert_eq!((reveal(1, 5.0), reveal(1, 1.5)), (Some((1, 2)), Some((2, 1))));
        assert_eq!((reveal(2, 5.0), reveal(9, 5.0)), (Some((3, 1)), None));
    }
}
