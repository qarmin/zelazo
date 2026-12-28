//! The icon an application keeps in the tray (the notification area), with its menu.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// What an application shows in the tray (see [`App::tray`](crate::App::tray)).
#[derive(Clone, Debug)]
pub struct Tray<Msg> {
    tooltip: String,
    icon: Option<TrayIcon>,
    items: Vec<TrayItem<Msg>>,
    on_click: Option<Msg>,
}

impl<Msg> Tray<Msg> {
    /// `tooltip` is what the pointer resting on the icon shows, usually the application's name and what it is doing.
    pub fn new(tooltip: impl Into<String>) -> Self {
        Self {
            tooltip: tooltip.into(),
            icon: None,
            items: Vec::new(),
            on_click: None,
        }
    }

    /// Without one the tray shows the icon of the window.
    #[must_use]
    pub fn icon(mut self, icon: TrayIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The menu, from the top.
    #[must_use]
    pub fn items(mut self, items: impl IntoIterator<Item = TrayItem<Msg>>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// The primary button on the icon; without it that opens the menu, as the secondary button always does.
    #[must_use]
    pub fn on_click(mut self, msg: Msg) -> Self {
        self.on_click = Some(msg);
        self
    }

    pub(crate) fn spec(&self) -> TraySpec {
        TraySpec {
            tooltip: self.tooltip.clone(),
            icon: self.icon.clone(),
            items: self.items.iter().map(TrayItem::spec).collect(),
            clickable: self.on_click.is_some(),
        }
    }

    pub(crate) fn message(self, press: &TrayPress) -> Result<Msg, TrayError> {
        match press {
            TrayPress::Click => self.on_click.ok_or(TrayError::NotClickable),
            TrayPress::Item(key) => match find(self.items, key) {
                Some((msg, true)) => Ok(msg),
                Some((_, false)) => Err(TrayError::Disabled(key.clone())),
                None => Err(TrayError::NoItem(key.clone())),
            },
        }
    }
}

/// The message of the item with this key and whether it is enabled.
fn find<Msg>(items: Vec<TrayItem<Msg>>, wanted: &str) -> Option<(Msg, bool)> {
    items.into_iter().find_map(|item| match item {
        TrayItem::Action { key, msg, enabled, .. } => (key == wanted).then_some((msg, enabled)),
        TrayItem::Separator => None,
        TrayItem::Menu { items, .. } => find(items, wanted),
    })
}

/// A line of the tray's menu.
#[derive(Clone, Debug)]
pub enum TrayItem<Msg> {
    Action {
        /// Names the item for tests and the control protocol; each only once in the menu, submenus included.
        key: String,
        label: String,
        msg: Msg,
        enabled: bool,
        /// `Some` for an item with a check mark, set or not.
        checked: Option<bool>,
    },
    Separator,
    Menu {
        label: String,
        items: Vec<Self>,
    },
}

impl<Msg> TrayItem<Msg> {
    pub fn action(key: impl Into<String>, label: impl Into<String>, msg: Msg) -> Self {
        Self::Action {
            key: key.into(),
            label: label.into(),
            msg,
            enabled: true,
            checked: None,
        }
    }

    pub fn menu(label: impl Into<String>, items: impl IntoIterator<Item = Self>) -> Self {
        Self::Menu {
            label: label.into(),
            items: items.into_iter().collect(),
        }
    }

    /// Of an action: gray and not to be pressed.
    #[must_use]
    pub fn disabled(mut self) -> Self {
        if let Self::Action { enabled, .. } = &mut self {
            *enabled = false;
        }
        self
    }

    /// Of an action: with a check mark, set or not.
    #[must_use]
    pub fn checked(mut self, set: bool) -> Self {
        if let Self::Action { checked, .. } = &mut self {
            *checked = Some(set);
        }
        self
    }

    fn spec(&self) -> TrayItemSpec {
        match self {
            Self::Action {
                key,
                label,
                enabled,
                checked,
                ..
            } => TrayItemSpec::Action {
                key: key.clone(),
                label: label.clone(),
                enabled: *enabled,
                checked: *checked,
            },
            Self::Separator => TrayItemSpec::Separator,
            Self::Menu { label, items } => TrayItemSpec::Menu {
                label: label.clone(),
                items: items.iter().map(Self::spec).collect(),
            },
        }
    }
}

/// A picture for the tray in straight (not premultiplied) RGBA, row after row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayIcon {
    rgba: Arc<[u8]>,
    width: u32,
    height: u32,
}

impl TrayIcon {
    /// `None` when `rgba` is not `width * height * 4` bytes or the picture is empty.
    pub fn new(rgba: impl Into<Arc<[u8]>>, width: u32, height: u32) -> Option<Self> {
        let rgba = rgba.into();
        let bytes = u64::from(width) * u64::from(height) * 4;
        (bytes > 0 && rgba.len() as u64 == bytes).then_some(Self { rgba, width, height })
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub const fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

/// The tray as it is shown, without the messages: what the window draws, and a test or an agent reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TraySpec {
    pub tooltip: String,
    #[serde(skip)]
    pub icon: Option<TrayIcon>,
    pub items: Vec<TrayItemSpec>,
    /// A click of the primary button is a message instead of opening the menu.
    pub clickable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayItemSpec {
    Action {
        key: String,
        label: String,
        enabled: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        checked: Option<bool>,
    },
    Separator,
    Menu {
        label: String,
        items: Vec<Self>,
    },
}

/// What the user did in the tray.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayPress {
    /// The primary button on the icon itself.
    Click,
    /// The item with this key.
    Item(String),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TrayError {
    #[error("the application shows nothing in the tray")]
    NoTray,
    #[error("the tray's menu has no item {0:?}")]
    NoItem(String),
    #[error("the item {0:?} of the tray's menu is disabled")]
    Disabled(String),
    #[error("a click on the tray icon opens its menu; it has no message")]
    NotClickable,
}
