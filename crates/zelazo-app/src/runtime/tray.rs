use super::{App, Runtime};
use crate::tray::{TrayError, TrayPress, TraySpec};

impl<A: App> Runtime<A> {
    /// What the application shows in the tray now (see [`App::tray`]).
    pub fn tray(&self) -> Option<TraySpec> {
        self.app.tray().map(|tray| tray.spec())
    }

    /// The user pressed the tray's icon or an item of its menu; the message goes to `update`.
    pub fn press_tray(&mut self, press: &TrayPress) -> Result<(), TrayError> {
        let msg = self.app.tray().ok_or(TrayError::NoTray)?.message(press)?;
        self.send(msg);
        Ok(())
    }
}
