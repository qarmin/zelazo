//! The system choosers of Android through `jni-high`'s result bridge. A directory is answered as a path of the shared
//! storage (readable with all files access). Files are copied from their `content://` addresses into the app's cache
//! (`PICKED_DIRECTORY`), because the system's document chooser answers with addresses that are not paths; the
//! filters of the dialog are not mapped to MIME types, every document can be chosen.

use std::path::PathBuf;

use jni_high::android::{activity::cache_dir, activity_result::pick_directory, documents};

use super::{DialogError, FileDialog};

const PICKED_DIRECTORY: &str = "picked";

impl FileDialog {
    pub(super) fn show_android(&self) -> Result<Vec<PathBuf>, DialogError> {
        if self.save {
            return Err(DialogError::NoBackend);
        }
        let chosen = if self.pick_directory {
            pick_directory().map(|path| path.into_iter().collect())
        } else {
            cache_dir().and_then(|cache| {
                documents::pick_files(documents::ANY_MIME_TYPE, self.multiple, &cache.join(PICKED_DIRECTORY))
            })
        };
        chosen.map_err(|error| DialogError::Spawn(error.to_string()))
    }
}
