use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamePolicy {
    NotNeeded,
    FromContentOrExplicit,
    Explicit,
}

macro_rules! roles {
    ($($variant:ident => $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[non_exhaustive]
        pub enum Role {
            #[default]
            $(#[serde(rename = $text)] $variant,)+
        }

        impl Role {
    /// Whether a node of this role holds a text with a caret and a selection of its own.
    pub const fn holds_caret(self) -> bool {
        matches!(self, Self::TextInput | Self::TextArea | Self::SelectableText)
    }

            /// Every role, in the order of the table.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }
    };
}

roles! {
    Group => "group",
    Label => "label",
    Heading => "heading",
    Button => "button",
    Link => "link",
    Checkbox => "checkbox",
    RadioButton => "radio_button",
    RadioGroup => "radio_group",
    Switch => "switch",
    TextInput => "text_input",
    TextArea => "text_area",
    SelectableText => "selectable_text",
    Slider => "slider",
    SpinButton => "spin_button",
    ComboBox => "combo_box",
    ProgressBar => "progress_bar",
    List => "list",
    ListItem => "list_item",
    Table => "table",
    Row => "row",
    Cell => "cell",
    ColumnHeader => "column_header",
    Tree => "tree",
    TreeItem => "tree_item",
    TabList => "tab_list",
    Tab => "tab",
    TabPanel => "tab_panel",
    MenuBar => "menu_bar",
    Menu => "menu",
    MenuItem => "menu_item",
    Dialog => "dialog",
    Tooltip => "tooltip",
    Status => "status",
    Image => "image",
    Video => "video",
    Canvas => "canvas",
    ScrollView => "scroll_view",
    Separator => "separator",
    Caret => "caret",
}

impl Role {
    pub const fn name_policy(self) -> NamePolicy {
        match self {
            Self::Button
            | Self::Link
            | Self::Checkbox
            | Self::RadioButton
            | Self::Switch
            | Self::MenuItem
            | Self::Tab => NamePolicy::FromContentOrExplicit,
            Self::TextInput
            | Self::TextArea
            | Self::Slider
            | Self::SpinButton
            | Self::ComboBox
            | Self::Dialog
            | Self::RadioGroup => NamePolicy::Explicit,
            _ => NamePolicy::NotNeeded,
        }
    }

    /// The roles one of which has to be above a node of this role: a screen reader says a place ("2 of 5") and moves
    /// among the neighbours only within one of them. Empty for a role that stands anywhere.
    pub const fn containers(self) -> &'static [Self] {
        match self {
            Self::ListItem => &[Self::List],
            Self::Row => &[Self::Table],
            Self::Cell | Self::ColumnHeader => &[Self::Row],
            Self::TreeItem => &[Self::Tree],
            Self::Tab => &[Self::TabList],
            Self::MenuItem => &[Self::Menu, Self::MenuBar],
            _ => &[],
        }
    }

    pub const fn needs_checked(self) -> bool {
        matches!(self, Self::Checkbox | Self::RadioButton | Self::Switch)
    }

    pub const fn needs_value(self) -> bool {
        matches!(self, Self::Slider | Self::SpinButton | Self::ProgressBar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_stable_snake_case() {
        assert_eq!(Role::RadioButton.as_str(), "radio_button");
        assert_eq!(serde_json::to_string(&Role::TextInput).unwrap(), "\"text_input\"");
        assert_eq!(serde_json::from_str::<Role>("\"combo_box\"").unwrap(), Role::ComboBox);
    }

    #[test]
    fn text_fields_need_an_explicit_name_but_buttons_may_use_their_content() {
        assert_eq!(Role::TextInput.name_policy(), NamePolicy::Explicit);
        assert_eq!(Role::Button.name_policy(), NamePolicy::FromContentOrExplicit);
        assert_eq!(Role::Group.name_policy(), NamePolicy::NotNeeded);
    }

    #[test]
    fn state_requirements() {
        assert!(Role::Switch.needs_checked());
        assert!(!Role::Button.needs_checked());
        assert!(Role::Slider.needs_value());
        assert!(!Role::TextInput.needs_value());
    }
}
