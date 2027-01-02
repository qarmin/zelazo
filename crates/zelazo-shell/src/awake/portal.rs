//! The `Inhibit` portal, which every desktop that counts the idle time itself answers.

use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, Sender, channel},
};

use zbus::{Connection, OwnedObjectPath, Variant};

use super::{Held, Hold};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INHIBIT: &str = "org.freedesktop.portal.Inhibit";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// The flag of the session becoming idle, among logging out, switching the user and suspending.
const IDLE: u32 = 8;

/// The thread that asked the portal closes the request when this is gone.
struct Asked(#[expect(dead_code, reason = "its drop is the message")] Sender<()>);

impl Hold for Asked {}

pub(super) fn hold(title: &str) -> Result<Option<Held>, String> {
    let (held, released) = channel();
    let reason = title.to_owned();
    std::thread::Builder::new()
        .name("zelazo-awake".to_owned())
        .spawn(move || {
            if let Err(error) = zbus::block_on(inhibit(&reason, &released)) {
                log::info!("the desktop portal does not keep the screen on: {error}");
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(Some(Box::new(Asked(held))))
}

async fn inhibit(reason: &str, released: &Receiver<()>) -> zbus::Result<()> {
    let connection = Connection::session().await?;
    let options = HashMap::from([("reason", Variant::from(reason))]);
    let answer = connection
        .call_method(Some(DESTINATION), PATH, Some(INHIBIT), "Inhibit", &("", IDLE, options))
        .await?;
    let request: OwnedObjectPath = answer.body().deserialize()?;
    // The hold sends nothing, it only goes away.
    while released.recv().is_ok() {}
    connection
        .call_method(Some(DESTINATION), &request, Some(REQUEST), "Close", &())
        .await?;
    Ok(())
}
