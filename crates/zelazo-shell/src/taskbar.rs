//! The window's button in the taskbar of Windows: a progress bar over it and a count in its corner.

use std::{ffi::c_void, ptr};

use windows_sys::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Shell::{TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TaskbarList},
            WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR},
        },
    },
    core::{GUID, HRESULT},
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use zelazo_app::TaskbarProgress;
use zelazo_ir::{Align, Dimension, Justify, LayoutStyle, Node, Size, Style};
use zelazo_raster_cpu::CpuRenderer;
use zelazo_scene::NoAssets;
use zelazo_text::{SharedText, TextMeasure};
use zelazo_theme::{Color, Theme};

const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xea1a_fb91_9e28_4b86_90e9_9e9f_8a5e_efaf);
const PROGRESS_STEPS: u64 = 1000;
/// The badge is laid out in this many units, which leaves room for two digits, and drawn at the size of a small icon.
const BADGE_UNITS: f32 = 20.0;
const BADGE_SIDE: f64 = 16.0;
const MOST_COUNTED: u32 = 99;
const ICON_VERSION: u32 = 0x0003_0000;

/// `ITaskbarList3`, whose table `windows-sys` does not have; the methods not called are only places.
#[repr(C)]
struct Methods {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    tabs: [usize; 4],
    mark_fullscreen_window: usize,
    set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> HRESULT,
    set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, i32) -> HRESULT,
    window_tabs: [usize; 4],
    thumb_bar: [usize; 3],
    set_overlay_icon: unsafe extern "system" fn(*mut c_void, HWND, HICON, *const u16) -> HRESULT,
}

struct ButtonMethods(*mut *const Methods);

impl ButtonMethods {
    fn new() -> Result<Self, HRESULT> {
        let mut list = ptr::null_mut();
        // SAFETY: winit initialized COM on this thread with its first window; the result is a pointer to an object whose first
        // field is the table above.
        unsafe {
            succeeded(CoCreateInstance(
                &TaskbarList,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &raw mut list,
            ))?;
            let list = Self(list.cast());
            succeeded((list.methods().hr_init)(list.0.cast()))?;
            Ok(list)
        }
    }

    fn methods(&self) -> &Methods {
        // SAFETY: the object is alive until `drop` and its table is static.
        unsafe { &**self.0 }
    }

    fn progress(&self, window: HWND, progress: TaskbarProgress) -> Result<(), HRESULT> {
        let (state, done) = match progress {
            TaskbarProgress::None => (TBPF_NOPROGRESS, None),
            TaskbarProgress::Indeterminate => (TBPF_INDETERMINATE, None),
            TaskbarProgress::Running(done) => (TBPF_NORMAL, Some(done)),
            TaskbarProgress::Paused(done) => (TBPF_PAUSED, Some(done)),
            TaskbarProgress::Failed(done) => (TBPF_ERROR, Some(done)),
        };
        // SAFETY: a method of a live object on the thread that made it.
        unsafe {
            if let Some(done) = done {
                let steps = (f64::from(done.clamp(0.0, 1.0)) * PROGRESS_STEPS as f64).round() as u64;
                succeeded((self.methods().set_progress_value)(
                    self.0.cast(),
                    window,
                    steps,
                    PROGRESS_STEPS,
                ))?;
            }
            succeeded((self.methods().set_progress_state)(self.0.cast(), window, state))
        }
    }

    /// The taskbar copies the icon.
    fn overlay(&self, window: HWND, icon: HICON, description: &str) -> Result<(), HRESULT> {
        let description: Vec<u16> = description.encode_utf16().chain([0]).collect();
        // SAFETY: as above; the text outlives the call.
        succeeded(unsafe { (self.methods().set_overlay_icon)(self.0.cast(), window, icon, description.as_ptr()) })
    }
}

impl Drop for ButtonMethods {
    fn drop(&mut self) {
        // SAFETY: gives back the one reference `new` got.
        unsafe { (self.methods().release)(self.0.cast()) };
    }
}

fn succeeded(result: HRESULT) -> Result<(), HRESULT> {
    if result < 0 { Err(result) } else { Ok(()) }
}

/// What the application asked the button to show, kept because a hidden window gets a new button when it is shown.
#[derive(Default)]
pub(crate) struct Taskbar {
    list: Option<ButtonMethods>,
    progress: TaskbarProgress,
    badge: Option<u32>,
}

impl Taskbar {
    pub(crate) fn set_progress(&mut self, window: &Window, progress: TaskbarProgress) {
        self.progress = progress;
        self.tell(window, |list, window| list.progress(window, progress));
    }

    pub(crate) fn set_badge(&mut self, window: &Window, count: Option<u32>, text: SharedText, theme: &Theme) {
        self.badge = count.filter(|count| *count > 0);
        let Some(count) = self.badge else {
            self.tell(window, |list, window| list.overlay(window, ptr::null_mut(), ""));
            return;
        };
        let side = (BADGE_SIDE * window.scale_factor()).round() as u32;
        let label = badge_label(count);
        let Some(png) = badge_picture(&label, side, text, theme) else {
            log::warn!("the badge {label} of the taskbar could not be drawn");
            return;
        };
        self.tell(window, |list, window| {
            // SAFETY: Windows reads a PNG as an icon and copies it; the icon is destroyed once, after the taskbar took its copy.
            unsafe {
                let icon = CreateIconFromResourceEx(
                    png.as_ptr(),
                    png.len() as u32,
                    1,
                    ICON_VERSION,
                    side as i32,
                    side as i32,
                    LR_DEFAULTCOLOR,
                );
                let shown = list.overlay(window, icon, &label);
                DestroyIcon(icon);
                shown
            }
        });
    }

    /// Everything again, for the new button of a window shown after it was hidden.
    pub(crate) fn show_again(&mut self, window: &Window, text: SharedText, theme: &Theme) {
        if self.progress != TaskbarProgress::None {
            self.set_progress(window, self.progress);
        }
        if self.badge.is_some() {
            self.set_badge(window, self.badge, text, theme);
        }
    }

    fn tell(&mut self, window: &Window, ask: impl FnOnce(&ButtonMethods, HWND) -> Result<(), HRESULT>) {
        let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw()) else {
            return;
        };
        let list = match self.list.take().map_or_else(ButtonMethods::new, Ok) {
            Ok(list) => self.list.insert(list),
            Err(error) => {
                log::warn!("no taskbar to show progress or a badge on ({error:#x})");
                return;
            }
        };
        if let Err(error) = ask(
            list,
            ptr::with_exposed_provenance_mut(handle.hwnd.get().cast_unsigned()),
        ) {
            log::warn!("the taskbar refused what the window asked of its button ({error:#x})");
        }
    }
}

fn badge_label(count: u32) -> String {
    if count > MOST_COUNTED {
        format!("{MOST_COUNTED}+")
    } else {
        count.to_string()
    }
}

/// A PNG of the count on a disc, `side` pixels wide.
fn badge_picture(label: &str, side: u32, text: SharedText, theme: &Theme) -> Option<Vec<u8>> {
    let size = Size {
        width: BADGE_UNITS,
        height: BADGE_UNITS,
    };
    let number = Node::text("count", label).style(Style {
        foreground: Some("color.on_danger".into()),
        typography: Some("type.caption".into()),
        ..Style::default()
    });
    let disc = Node::container("badge")
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(BADGE_UNITS),
                height: Dimension::Px(BADGE_UNITS),
            },
            align_items: Align::Center,
            justify: Justify::Center,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some("color.danger".into()),
            radius: Some("radius.full".into()),
            ..Style::default()
        })
        .with_children([number]);
    let measure = TextMeasure::new(text.clone(), theme.clone());
    let layout = zelazo_layout::layout_window(&disc, size, &measure);
    let scene = zelazo_scene::build_scene(&disc, &layout, theme).list;
    let scene = scene.scaled(side as f32 / BADGE_UNITS);
    let drawn = CpuRenderer::new(text).render(&scene, side, side, Color::rgba(0, 0, 0, 0), &NoAssets);
    drawn.ok()?.frame.to_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_badge_is_a_disc_with_its_count_and_clear_corners() {
        for label in ["3", "42", "99+"] {
            let png = badge_picture(label, 32, SharedText::new(), &Theme::dark()).unwrap();
            let picture = imagia_rgba(&png);
            assert_eq!(picture[3], 0, "the corner is clear");
            assert_eq!(picture[(16 * 32 + 1) * 4 + 3], 255, "the disc reaches the edge");
        }
    }

    #[test]
    fn large_counts_are_cut() {
        assert_eq!(badge_label(99), "99");
        assert_eq!(badge_label(100), "99+");
    }

    fn imagia_rgba(png: &[u8]) -> Vec<u8> {
        zelazo_raster_cpu::Frame::from_png(png).unwrap().data().to_vec()
    }
}
