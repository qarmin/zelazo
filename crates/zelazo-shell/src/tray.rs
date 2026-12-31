//! The application's icon in the tray, kept as `App::tray` says after every update. The menu is the system's own.

use std::sync::Arc;

use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};
use winit::event_loop::EventLoopProxy;
use zelazo_app::{TrayItemSpec, TrayPress, TraySpec};

use crate::{WindowIcon, window::ShellEvent};

/// The tray's icon at 100%.
#[cfg(windows)]
const SIDE: f64 = 16.0;

pub(crate) struct Tray {
    icon: tray_icon::TrayIcon,
    shown: TraySpec,
}

/// What an icon of its own is missing falls back to.
pub(crate) struct WindowLook<'a> {
    pub icon: Option<&'a WindowIcon>,
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "only an executable of Windows has icons of many sizes")
    )]
    pub scale: f64,
}

impl Tray {
    /// Puts the icon there. On the thread of the event loop, which macOS and Windows require.
    pub(crate) fn new(
        spec: TraySpec,
        window: &WindowLook<'_>,
        proxy: &EventLoopProxy<ShellEvent>,
    ) -> Result<Self, String> {
        listen(proxy);
        let mut builder = TrayIconBuilder::new()
            .with_tooltip(&spec.tooltip)
            .with_title(&spec.tooltip)
            .with_menu(Box::new(menu(&spec.items)?))
            .with_menu_on_left_click(!spec.clickable);
        match icon(&spec, window) {
            Some(icon) => builder = builder.with_icon(icon),
            None => {
                log::warn!("the tray has no icon: give one to `Tray::icon`, `WindowOptions::icon` or the executable");
            }
        }
        let icon = builder.build().map_err(|error| error.to_string())?;
        Ok(Self { icon, shown: spec })
    }

    /// Changes only what differs: a menu that is open closes when it is replaced.
    pub(crate) fn show(&mut self, spec: TraySpec, window: &WindowLook<'_>) -> Result<(), String> {
        if spec.tooltip != self.shown.tooltip {
            self.icon
                .set_tooltip(Some(&spec.tooltip))
                .map_err(|error| error.to_string())?;
            self.icon.set_title(Some(&spec.tooltip));
        }
        if spec.icon != self.shown.icon {
            self.icon
                .set_icon(icon(&spec, window))
                .map_err(|error| error.to_string())?;
        }
        if spec.items != self.shown.items {
            self.icon.set_menu(Some(Box::new(menu(&spec.items)?)));
        }
        if spec.clickable != self.shown.clickable {
            self.icon.set_show_menu_on_left_click(!spec.clickable);
        }
        self.shown = spec;
        Ok(())
    }
}

fn listen(proxy: &EventLoopProxy<ShellEvent>) {
    let clicks = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            drop(clicks.send_event(ShellEvent::Tray(TrayPress::Click)));
        }
    }));
    let items = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        drop(items.send_event(ShellEvent::Tray(TrayPress::Item(event.id.0))));
    })));
}

fn icon(spec: &TraySpec, window: &WindowLook<'_>) -> Option<Icon> {
    let own = spec.icon.as_ref().map(|icon| (icon.rgba(), icon.size()));
    if let Some((rgba, (width, height))) = own.or_else(|| window.icon.map(WindowIcon::picture)) {
        return Icon::from_rgba(rgba.to_vec(), width, height).ok();
    }
    #[cfg(windows)]
    {
        let side = (SIDE * window.scale).round() as u32;
        Icon::from_resource(crate::exe_icon::ICON_RESOURCE_ID, Some((side, side))).ok()
    }
    #[cfg(not(windows))]
    None
}

fn menu(items: &[TrayItemSpec]) -> Result<Menu, String> {
    let menu = Menu::new();
    for item in items {
        menu.append(line(item)?.as_ref()).map_err(|error| error.to_string())?;
    }
    Ok(menu)
}

fn line(item: &TrayItemSpec) -> Result<Box<dyn IsMenuItem>, String> {
    Ok(match item {
        TrayItemSpec::Action {
            key,
            label,
            enabled,
            checked: Some(checked),
        } => Box::new(CheckMenuItem::with_id(
            key.as_str(),
            literal(label),
            *enabled,
            *checked,
            None,
        )),
        TrayItemSpec::Action {
            key, label, enabled, ..
        } => Box::new(MenuItem::with_id(key.as_str(), literal(label), *enabled, None)),
        TrayItemSpec::Separator => Box::new(PredefinedMenuItem::separator()),
        TrayItemSpec::Menu { label, items } => {
            let submenu = Submenu::new(literal(label), true);
            for item in items {
                submenu
                    .append(line(item)?.as_ref())
                    .map_err(|error| error.to_string())?;
            }
            Box::new(submenu)
        }
    })
}

/// A single `&` would underline the letter after it instead of showing.
fn literal(label: &str) -> String {
    label.replace('&', "&&")
}
