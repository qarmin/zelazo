//! The address of a directory the Android chooser returns (`content://com.android.externalstorage.documents/tree/primary%3ADCIM%2FCamera`) as the path it stands for on the shared storage, which an app with all files access reads like any other path.

use std::path::PathBuf;

const TREE_MARKER: &str = "/tree/";
const PRIMARY_VOLUME: &str = "primary";
const PRIMARY_ROOT: &str = "/storage/emulated/0";
const VOLUMES_ROOT: &str = "/storage";

pub(super) fn tree_uri_path(uri: &str) -> Option<PathBuf> {
    let (_, tree) = uri.split_once(TREE_MARKER)?;
    let document = percent_decode(tree.split('/').next()?)?;
    let (volume, relative) = document.split_once(':')?;
    let root = if volume == PRIMARY_VOLUME {
        PathBuf::from(PRIMARY_ROOT)
    } else if volume.is_empty() || volume.contains('/') {
        return None;
    } else {
        PathBuf::from(VOLUMES_ROOT).join(volume)
    };
    Some(if relative.is_empty() { root } else { root.join(relative) })
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let pair = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_of_the_internal_storage_and_of_a_card() {
        let primary = "content://com.android.externalstorage.documents/tree/primary%3ADCIM%2FCamera";
        assert_eq!(
            tree_uri_path(primary),
            Some(PathBuf::from("/storage/emulated/0/DCIM/Camera"))
        );
        let card = "content://com.android.externalstorage.documents/tree/1A2B-3C4D%3Amusic";
        assert_eq!(tree_uri_path(card), Some(PathBuf::from("/storage/1A2B-3C4D/music")));
        assert_eq!(
            tree_uri_path("content://com.android.externalstorage.documents/tree/primary%3A"),
            Some(PathBuf::from("/storage/emulated/0"))
        );
    }

    #[test]
    fn what_is_no_tree_of_the_storage_has_no_path() {
        assert_eq!(tree_uri_path("content://media/external/file/12"), None);
        assert_eq!(tree_uri_path("content://x/tree/%zz"), None);
        assert_eq!(tree_uri_path("content://x/tree/nocolon"), None);
    }
}
