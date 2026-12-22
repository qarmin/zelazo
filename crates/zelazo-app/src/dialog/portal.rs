//! The file chooser of the XDG desktop portal (`org.freedesktop.portal.FileChooser`) over D-Bus: what a system has
//! without `zenity` and `kdialog`. The call returns a request object; the answer is its `Response` signal, which is
//! subscribed to before the call so it cannot be missed.

use std::{collections::HashMap, os::unix::ffi::OsStringExt, path::PathBuf};

use futures_lite::StreamExt;
use zbus::{Connection, OwnedVariant, Proxy, Variant};

use super::{DialogError, FileDialog};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";
const REQUEST_PATH: &str = "/org/freedesktop/portal/desktop/request";
const RESPONSE_SUCCESS: u32 = 0;

pub(super) fn show(dialog: &FileDialog) -> Result<Vec<PathBuf>, DialogError> {
    zbus::block_on(choose(dialog)).map_err(|error| DialogError::Spawn(error.to_string()))
}

async fn choose(dialog: &FileDialog) -> zbus::Result<Vec<PathBuf>> {
    let connection = Connection::session().await?;
    let sender = connection
        .unique_name()
        .map_or_else(String::new, |name| name.trim_start_matches(':').replace('.', "_"));
    let token = format!("zelazo{}", std::process::id());
    let request_path = format!("{REQUEST_PATH}/{sender}/{token}");
    let request = Proxy::new(&connection, DESTINATION, request_path, REQUEST).await?;
    let mut responses = request.receive_signal("Response").await?;
    let chooser = Proxy::new(&connection, DESTINATION, OBJECT, FILE_CHOOSER).await?;
    let method = if dialog.save { "SaveFile" } else { "OpenFile" };
    chooser
        .call_method(method, &("", dialog.title.as_str(), options(dialog, &token)))
        .await?;
    let Some(message) = responses.next().await else {
        return Ok(Vec::new());
    };
    let (response, results): (u32, HashMap<String, OwnedVariant>) = message.body().deserialize()?;
    if response != RESPONSE_SUCCESS {
        return Ok(Vec::new());
    }
    let uris = results
        .get("uris")
        .and_then(|value| <Vec<String>>::try_from(value.try_clone().ok()?).ok())
        .unwrap_or_default();
    Ok(uris
        .iter()
        .filter_map(|uri| crate::clipboard_files::path_of_uri(uri))
        .collect())
}

fn options<'a>(dialog: &'a FileDialog, token: &'a str) -> HashMap<&'static str, Variant<'a>> {
    let mut options = HashMap::new();
    options.insert("handle_token", Variant::from(token));
    if dialog.multiple {
        options.insert("multiple", Variant::from(true));
    }
    if dialog.pick_directory {
        options.insert("directory", Variant::from(true));
    }
    if let Some(directory) = &dialog.directory {
        let mut bytes = directory.clone().into_os_string().into_vec();
        bytes.push(0);
        options.insert("current_folder", Variant::from(bytes));
    }
    if let Some(name) = dialog.file_name.as_ref().filter(|_| dialog.save) {
        options.insert("current_name", Variant::from(name.as_str()));
    }
    if !dialog.filters.is_empty() {
        let filters: Vec<(&str, Vec<(u32, String)>)> = dialog
            .filters
            .iter()
            .map(|(name, extensions)| {
                (
                    name.as_str(),
                    extensions
                        .iter()
                        .map(|extension| (GLOB_PATTERN, format!("*.{extension}")))
                        .collect(),
                )
            })
            .collect();
        options.insert("filters", Variant::from(filters));
    }
    options
}

/// The type of a filter entry that is a glob pattern (0), as opposed to a MIME type (1).
const GLOB_PATTERN: u32 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_carry_the_modes_and_a_nul_ended_folder() {
        let dialog = FileDialog::new("x").multiple().pick_directory().directory("/tmp");
        let options = options(&dialog, "t");
        assert_eq!(options.get("multiple"), Some(&Variant::from(true)));
        assert_eq!(options.get("directory"), Some(&Variant::from(true)));
        assert_eq!(options.get("current_folder"), Some(&Variant::from(b"/tmp\0".to_vec())));
    }
}
