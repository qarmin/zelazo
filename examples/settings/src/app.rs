use serde::{Deserialize, Serialize};
use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, RevealFocus, Size, Style, tokens::color};
use zelazo_widgets::{
    Date, ElementExt, button, caption, card, checkbox, column, dialog, error_text, heading, muted, progress_bar, row,
    select_list, separator, spacer, switch, text_input,
};

use crate::{
    service::Profile,
    tr::{self, ids},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    Profile,
    Appearance,
    About,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Msg {
    Go(Page),
    Name(String),
    Email(String),
    Newsletter(bool),
    PickTheme(usize),
    Compact(bool),
    Save,
    Confirm,
    Cancel,
    Progress(f32),
    Saved,
    SaveFailed,
    /// One of `tr::LOCALES`; an unknown one shows Polish.
    Locale(String),
}

const RELEASED: Date = Date {
    year: 2027,
    month: 1,
    day: 2,
};

pub const THEMES: [&str; 2] = ["Ciemny", "Jasny"];

pub const NAME_REQUIRED: &str = "Podaj imię";
pub const EMAIL_INVALID: &str = "Podaj poprawny adres e-mail";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub page: Page,
    pub name: String,
    pub email: String,
    pub newsletter: bool,
    pub theme_index: usize,
    pub compact: bool,
    pub show_errors: bool,
    pub dialog_open: bool,
    pub saving: Option<f32>,
    pub saved: bool,
    pub save_failed: bool,
    pub profile: Profile,
    /// Save requests so far; the profile decides from the number whether one fails.
    pub attempts: u32,
    /// One of `tr::LOCALES`.
    pub locale: String,
}

const SIDEBAR_WIDTH: f32 = 180.0;
/// The narrowest window with room for the fields beside the sidebar.
const SIDE_BY_SIDE: f32 = 480.0;

impl Default for Settings {
    fn default() -> Self {
        Self {
            page: Page::Profile,
            name: String::new(),
            email: String::new(),
            newsletter: false,
            theme_index: 0,
            compact: false,
            show_errors: false,
            dialog_open: false,
            saving: None,
            saved: false,
            save_failed: false,
            profile: Profile::current(),
            attempts: 0,
            locale: tr::default_locale().to_owned(),
        }
    }
}

impl Settings {
    pub fn name_error(&self) -> Option<&'static str> {
        self.name.trim().is_empty().then_some(NAME_REQUIRED)
    }

    pub fn email_error(&self) -> Option<&'static str> {
        (!self.email.contains('@') || !self.email.contains('.')).then_some(EMAIL_INVALID)
    }

    pub fn is_valid(&self) -> bool {
        self.name_error().is_none() && self.email_error().is_none()
    }

    /// The built-in theme the appearance page selected; the shell applies it with `set_theme`.
    pub fn theme(&self) -> zelazo_theme::Builtin {
        if self.theme_index == 1 {
            zelazo_theme::Builtin::Light
        } else {
            zelazo_theme::Builtin::Dark
        }
    }
}

impl App for Settings {
    type Msg = Msg;

    fn language(&self) -> Option<String> {
        (self.locale != zelazo_i18n::PSEUDO).then(|| self.locale.clone())
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Go(page) => self.page = page,
            Msg::Name(name) => self.name = name,
            Msg::Email(email) => self.email = email,
            Msg::Newsletter(value) => self.newsletter = value,
            Msg::PickTheme(index) => self.theme_index = index.min(THEMES.len() - 1),
            Msg::Compact(value) => self.compact = value,
            Msg::Save if self.is_valid() => self.dialog_open = true,
            Msg::Save => self.show_errors = true,
            Msg::Confirm => {
                self.dialog_open = false;
                self.saving = Some(0.0);
                self.saved = false;
                self.save_failed = false;
                self.attempts += 1;
                let answer = if self.profile.fails(self.attempts) {
                    Msg::SaveFailed
                } else {
                    Msg::Saved
                };
                if self.profile.latency_ms == 0 {
                    return Task::run(move || answer);
                }
                return Task::after(self.profile.latency(), answer);
            }
            Msg::Cancel => self.dialog_open = false,
            Msg::Progress(value) => self.saving = Some(value),
            Msg::Saved => {
                self.saving = None;
                self.saved = true;
            }
            Msg::SaveFailed => {
                self.saving = None;
                self.save_failed = true;
            }
            Msg::Locale(locale) => self.locale = locale,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut layout = LayoutStyle {
            gap: cx.space(Space::Lg),
            padding: Edges::all(cx.space(Space::Lg)),
            ..LayoutStyle::default()
        };
        if is_narrow(cx) {
            layout.direction = FlexDirection::Column;
            layout.overflow_y = Overflow::Scroll;
        }
        let mut root = Element::container("root")
            .layout(layout)
            .style(Style {
                fill: Some(color::BACKGROUND.into()),
                ..Style::default()
            })
            .reveals_focus(RevealFocus::Nearest)
            .child(self.sidebar(cx))
            .child(self.content(cx));
        if self.dialog_open {
            root = root.child(self.confirm_dialog(cx));
        }
        root
    }
}

/// Whether the sidebar stands over the page instead of beside it.
fn is_narrow(cx: &ViewCx) -> bool {
    let (window, _) = cx.window_size();
    window > 0.0 && window < cx.beside_text(SIDE_BY_SIDE)
}

/// Changes the layout of an element after a widget built it.
fn adjust<Msg>(element: Element<Msg>, edit: impl FnOnce(&mut LayoutStyle)) -> Element<Msg> {
    element.map_node(|mut node| {
        edit(&mut node.layout);
        node
    })
}

impl Settings {
    fn tr(&self, id: &str) -> String {
        tr::text(&self.locale, id)
    }

    fn sidebar(&self, cx: &ViewCx) -> Element<Msg> {
        let item = |key: &'static str, label: String, page: Page| {
            let nav = button(cx, key, label);
            let nav = if self.page == page { nav.primary() } else { nav.ghost() };
            nav.on_press(Msg::Go(page))
        };
        let sidebar = column(
            cx,
            "sidebar",
            Space::Xs,
            [
                item("nav-profile", self.tr(ids::NAV_PROFILE), Page::Profile),
                item("nav-appearance", self.tr(ids::NAV_APPEARANCE), Page::Appearance),
                item("nav-about", self.tr(ids::NAV_ABOUT), Page::About),
            ],
        );
        adjust(sidebar, |layout| {
            layout.size = Size {
                width: if is_narrow(cx) {
                    Dimension::Auto
                } else {
                    Dimension::Px(cx.beside_text(SIDEBAR_WIDTH))
                },
                height: Dimension::Auto,
            };
            layout.shrink = 0.0;
        })
    }

    fn content(&self, cx: &ViewCx) -> Element<Msg> {
        let page = match self.page {
            Page::Profile => self.profile(cx),
            Page::Appearance => self.appearance(cx),
            Page::About => self.about(cx),
        };
        adjust(card(cx, "content", [page]), |layout| {
            layout.grow = 1.0;
            layout.min_size.width = Dimension::Px(0.0);
            if is_narrow(cx) {
                layout.shrink = 0.0;
            } else {
                layout.overflow_y = Overflow::Scroll;
            }
        })
        .reveals_focus(RevealFocus::Nearest)
    }

    fn profile(&self, cx: &ViewCx) -> Element<Msg> {
        let field = |key: &'static str,
                     label: String,
                     value: &str,
                     placeholder: String,
                     error: Option<String>,
                     on_input: fn(String) -> Msg| {
            let input = text_input(cx, key, label.clone(), value.to_owned())
                .placeholder(placeholder)
                .build()
                .on_input(on_input);
            let mut group = column(
                cx,
                &format!("{key}-group"),
                Space::Xs,
                [muted(&format!("{key}-label"), label), input],
            );
            if let (true, Some(message)) = (self.show_errors, error) {
                group = group.child(error_text(&format!("{key}-error"), message));
            }
            group
        };
        let mut body = vec![
            heading("profile-title", self.tr(ids::PROFILE_TITLE)),
            field(
                "name",
                self.tr(ids::NAME_LABEL),
                &self.name,
                self.tr(ids::NAME_PLACEHOLDER),
                self.name_error().map(|_| self.tr(ids::NAME_REQUIRED)),
                Msg::Name,
            ),
            field(
                "email",
                self.tr(ids::EMAIL_LABEL),
                &self.email,
                self.tr(ids::EMAIL_PLACEHOLDER),
                self.email_error().map(|_| self.tr(ids::EMAIL_INVALID)),
                Msg::Email,
            ),
            checkbox(cx, "newsletter", self.tr(ids::NEWSLETTER), self.newsletter).on_toggle(Msg::Newsletter),
        ];
        if let Some(progress) = self.saving {
            body.push(column(
                cx,
                "saving",
                Space::Xs,
                [
                    caption("saving-caption", self.tr(ids::SAVING)),
                    progress_bar("save-progress", self.tr(ids::SAVE_PROGRESS), progress),
                ],
            ));
        }
        if self.saved {
            body.push(muted("saved-note", self.tr(ids::SAVED)));
        }
        if self.save_failed {
            body.push(error_text("save-failed-note", self.tr(ids::SAVE_FAILED)));
        }
        body.push(separator("profile-rule"));
        body.push(row(
            cx,
            "profile-actions",
            Space::Sm,
            [
                spacer("profile-gap"),
                button(cx, "save", self.tr(ids::SAVE))
                    .disabled(self.saving.is_some())
                    .on_press(Msg::Save),
            ],
        ));
        column(cx, "profile", Space::Md, body)
    }

    fn appearance(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "appearance",
            Space::Md,
            [
                heading("appearance-title", self.tr(ids::APPEARANCE_TITLE)),
                muted("theme-label", self.tr(ids::THEME_LABEL)),
                select_list(
                    cx,
                    "theme",
                    self.tr(ids::THEME_LABEL),
                    [self.tr(ids::THEME_DARK), self.tr(ids::THEME_LIGHT)],
                    Some(self.theme_index),
                )
                .on_select(Msg::PickTheme),
                switch(cx, "compact", self.tr(ids::COMPACT), self.compact).on_toggle(Msg::Compact),
            ],
        )
    }

    fn about(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "about",
            Space::Md,
            [
                heading("about-title", self.tr(ids::ABOUT_TITLE)),
                muted("about-name", "zelazo settings example"),
                caption(
                    "about-version",
                    tr::text_with(&self.locale, ids::ABOUT_VERSION, &[("version", "0.1.0".into())]),
                ),
                caption(
                    "about-released",
                    tr::text_with(
                        &self.locale,
                        ids::ABOUT_RELEASED,
                        &[("date", tr::date(&self.locale, RELEASED).into())],
                    ),
                ),
                muted("about-license", self.tr(ids::ABOUT_LICENSE)),
            ],
        )
    }

    fn confirm_dialog(&self, cx: &ViewCx) -> Element<Msg> {
        let actions = row(
            cx,
            "confirm-actions",
            Space::Sm,
            [
                spacer("confirm-gap"),
                button(cx, "confirm-cancel", self.tr(ids::CANCEL))
                    .secondary()
                    .on_press(Msg::Cancel),
                button(cx, "confirm-ok", self.tr(ids::SAVE)).on_press(Msg::Confirm),
            ],
        );
        dialog(
            cx,
            "confirm",
            &self.tr(ids::CONFIRM_TITLE),
            [muted("confirm-text", self.tr(ids::CONFIRM_TEXT)), actions],
        )
        .on_key(|key, _| (key == Key::Escape).then_some(Msg::Cancel))
    }
}
