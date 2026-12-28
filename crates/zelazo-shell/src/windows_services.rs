//! Notifications and sounds of Windows. A notification goes through an icon of the notification area that lives as long as the
//! message shows: a toast of its own would need the application registered in the registry or the Start menu, which is
//! an installer's work.

use std::{
    mem, ptr,
    sync::Once,
    time::{Duration, Instant},
};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON, NIIF_RESPECT_QUIET_TIME,
                NIIF_USER, NIM_ADD, NIM_DELETE, NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK,
                NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GetMessageW,
                GetSystemMetrics, HICON, HWND_MESSAGE, IDI_INFORMATION, IMAGE_ICON, KillTimer, LR_DEFAULTCOLOR,
                LoadIconW, LoadImageW, MSG, PostQuitMessage, RegisterClassW, SM_CXICON, SM_CXSMICON, SetTimer, WM_APP,
                WM_TIMER, WNDCLASSW,
            },
        },
    },
    w,
};
use zelazo_app::Sound;

use crate::exe_icon::ICON_RESOURCE_ID;

const CLASS: *const u16 = w!("zelazo_notification");
const ICON_MESSAGE: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
const TIMER_ID: usize = 1;
/// Windows says when the message is gone, except when it never showed it (focus assist): then the icon goes after this.
const LONGEST: Duration = Duration::from_secs(30);

/// An icon loaded for one notification.
struct OwnIcon(HICON);

impl OwnIcon {
    fn of_executable(side: i32) -> Option<Self> {
        // SAFETY: loads a resource of this module by its ordinal; null when there is none.
        let icon = unsafe {
            LoadImageW(
                GetModuleHandleW(ptr::null()),
                ptr::without_provenance(usize::from(ICON_RESOURCE_ID)),
                IMAGE_ICON,
                side,
                side,
                LR_DEFAULTCOLOR,
            )
        };
        (!icon.is_null()).then_some(Self(icon))
    }
}

impl Drop for OwnIcon {
    fn drop(&mut self) {
        // SAFETY: loaded without LR_SHARED, so it is this owner's to destroy, once.
        unsafe { DestroyIcon(self.0) };
    }
}

pub(crate) fn notify(name: &str, title: &str, body: &str) {
    let (name, title, body) = (name.to_owned(), title.to_owned(), body.to_owned());
    let shown = std::thread::Builder::new()
        .name("notification".to_owned())
        .spawn(move || {
            if let Err(error) = show(&name, &title, &body) {
                log::warn!("notification: {error}");
            }
        });
    if let Err(error) = shown {
        log::warn!("notification: {error}");
    }
}

/// Shows the message and stays until it is gone.
fn show(name: &str, title: &str, body: &str) -> std::io::Result<()> {
    // SAFETY: the window, its timer and the icon belong to this thread, which outlives them; the structures are plain data for
    // which zero is a valid start, and the icons live until the function returns.
    unsafe {
        let window = message_window()?;
        let (small, large) = (
            OwnIcon::of_executable(GetSystemMetrics(SM_CXSMICON)),
            OwnIcon::of_executable(GetSystemMetrics(SM_CXICON)),
        );
        let mut data: NOTIFYICONDATAW = mem::zeroed();
        data.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = window;
        data.uID = ICON_ID;
        data.uFlags = NIF_ICON | NIF_INFO | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = ICON_MESSAGE;
        data.hIcon = small
            .as_ref()
            .map_or_else(|| LoadIconW(ptr::null_mut(), IDI_INFORMATION), |icon| icon.0);
        data.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
        if let Some(icon) = &large {
            data.dwInfoFlags |= NIIF_USER | NIIF_LARGE_ICON;
            data.hBalloonIcon = icon.0;
        } else {
            data.dwInfoFlags |= NIIF_INFO;
        }
        put(&mut data.szTip, name);
        put(&mut data.szInfoTitle, title);
        // An empty text means "take the message away".
        put(&mut data.szInfo, if body.is_empty() { " " } else { body });
        if Shell_NotifyIconW(NIM_ADD, &raw const data) == 0 {
            DestroyWindow(window);
            return Err(std::io::Error::other("the notification area took no icon"));
        }
        wait_until_gone(window);
        Shell_NotifyIconW(NIM_DELETE, &raw const data);
        DestroyWindow(window);
    }
    Ok(())
}

fn message_window() -> std::io::Result<HWND> {
    static CLASS_REGISTERED: Once = Once::new();
    // SAFETY: the class name is static and the procedure is a function of this module.
    unsafe {
        let module = GetModuleHandleW(ptr::null());
        CLASS_REGISTERED.call_once(|| {
            let mut class: WNDCLASSW = mem::zeroed();
            class.lpfnWndProc = Some(on_message);
            class.hInstance = module;
            class.lpszClassName = CLASS;
            RegisterClassW(&raw const class);
        });
        let window = CreateWindowExW(
            0,
            CLASS,
            ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            module,
            ptr::null(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(window)
    }
}

fn wait_until_gone(window: HWND) {
    let until = Instant::now() + LONGEST;
    // SAFETY: the messages are those of this thread's own window.
    unsafe {
        SetTimer(window, TIMER_ID, LONGEST.as_millis() as u32, None);
        let mut message: MSG = mem::zeroed();
        while Instant::now() < until && GetMessageW(&raw mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&raw const message);
        }
        KillTimer(window, TIMER_ID);
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let gone = [NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK];
    // SAFETY: plain calls with what the system handed to this procedure.
    unsafe {
        match message {
            ICON_MESSAGE if gone.contains(&(lparam as u32)) => PostQuitMessage(0),
            WM_TIMER => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    0
}

/// `text` cut to the field with its closing zero, never in the middle of a character.
fn put(field: &mut [u16], text: &str) {
    let room = field.len().saturating_sub(1);
    let mut taken = 0;
    let fitting = text.chars().take_while(|character| {
        taken += character.len_utf16();
        taken <= room
    });
    let units: Vec<u16> = fitting.collect::<String>().encode_utf16().chain([0]).collect();
    for (slot, unit) in field.iter_mut().zip(units) {
        *slot = unit;
    }
}

pub(crate) fn play_sound(sound: Sound) {
    let alias = match sound {
        Sound::Complete => w!("SystemAsterisk"),
        Sound::Warning => w!("SystemExclamation"),
        Sound::Error => w!("SystemHand"),
    };
    // SAFETY: a static name of the user's sound scheme; the sound plays on a thread of the system.
    if unsafe { PlaySoundW(alias, ptr::null_mut(), SND_ALIAS | SND_ASYNC | SND_NODEFAULT) } == 0 {
        log::warn!("the sound scheme has no sound for {sound:?}, or there is no device to play it");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_between_characters() {
        let mut field = [7u16; 4];
        put(&mut field, "ab\u{1f600}");
        assert_eq!(field[..3], [u16::from(b'a'), u16::from(b'b'), 0]);
        put(&mut field, "a\u{1f600}");
        assert_eq!(String::from_utf16_lossy(&field[..3]), "a\u{1f600}");
        assert_eq!(field[3], 0);
    }
}
