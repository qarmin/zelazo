use jni::{jni_sig, jni_str, objects::JValue};

use crate::{activity::Android, error::AndroidError};

const ACTION_OPEN_DOCUMENT_TREE: &str = "android.intent.action.OPEN_DOCUMENT_TREE";

impl Android {
    /// Shows the system directory chooser and waits for the answer; the tree's `content://` address, or `None` when
    /// the user went back. Blocks: call it from a worker thread (`Task::run`), not from the one that draws.
    pub fn pick_directory_uri(&self) -> Result<Option<String>, AndroidError> {
        let answer = self.start_for_result(|env, _activity| {
            let action = env.new_string(ACTION_OPEN_DOCUMENT_TREE)?;
            Ok(env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!((action: java.lang.String) -> void),
                &[JValue::Object(&action)],
            )?)
        })?;
        let outcome = answer
            .recv()
            .map_err(|_| AndroidError::Unavailable("an answer of the chooser"))?;
        Ok(outcome.uri.filter(|_| outcome.ok))
    }
}
