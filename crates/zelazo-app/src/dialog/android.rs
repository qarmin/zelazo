//! The directory chooser of Android (`ACTION_OPEN_DOCUMENT_TREE`), answered through `zelazo-android`'s result bridge. The tree's address is turned into a path, which the app can open with all files access. Files are not chosen here: the system's document chooser answers with addresses that are not paths.

use std::path::PathBuf;

use super::{DialogError, FileDialog, tree::tree_uri_path};

impl FileDialog {
    pub(super) fn show_android(&self) -> Result<Vec<PathBuf>, DialogError> {
        if !self.pick_directory {
            return Err(DialogError::NoBackend);
        }
        let android = zelazo_android::Android::current().ok_or(DialogError::NoBackend)?;
        match android.pick_directory_uri() {
            Ok(Some(uri)) => tree_uri_path(&uri)
                .map(|path| vec![path])
                .ok_or_else(|| DialogError::Spawn(format!("no path for {uri}"))),
            Ok(None) => Ok(Vec::new()),
            Err(error) => Err(DialogError::Spawn(error.to_string())),
        }
    }
}
