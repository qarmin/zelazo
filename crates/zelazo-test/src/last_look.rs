//! The last look of every harness: with `ZELAZO_TEST_SHOTS=<dir>` a harness writes its last frame and tree into
//! `<dir>` when it is dropped, named after the test that ran it. The state a test ended in, or failed in, can then be
//! looked at without changing the test.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::HarnessError;
use crate::harness::HarnessCore;

pub const SHOTS_VAR: &str = "ZELAZO_TEST_SHOTS";

/// A file name from the name of the test thread (`module::test` becomes `module__test`), `harness` outside a test.
fn stem_of(thread: Option<&str>) -> String {
    let name = thread.filter(|name| *name != "main").unwrap_or("harness");
    name.replace("::", "__")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The first harness of a test takes the plain name, the next ones `-2`, `-3`, ... in this process.
fn numbered(stem: String) -> String {
    static TAKEN: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
    let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
    let count = taken.get_or_insert_with(HashMap::new).entry(stem.clone()).or_insert(0);
    *count += 1;
    if *count == 1 { stem } else { format!("{stem}-{count}") }
}

fn write(path: PathBuf, contents: &[u8]) -> Result<(), HarnessError> {
    std::fs::write(&path, contents).map_err(|error| HarnessError::Write {
        path,
        reason: error.to_string(),
    })
}

impl HarnessCore {
    /// Writes `<stem>.png` and `<stem>.tree.json` of the current frame into `dir`; returns the path of the picture.
    pub fn leave_last_look(&mut self, dir: &Path, stem: &str) -> Result<PathBuf, HarnessError> {
        std::fs::create_dir_all(dir).map_err(|error| HarnessError::Write {
            path: dir.to_owned(),
            reason: error.to_string(),
        })?;
        let png = dir.join(format!("{stem}.png"));
        self.save_png(&png)?;
        let tree = self.tree_json()?;
        write(dir.join(format!("{stem}.tree.json")), tree.as_bytes())?;
        Ok(png)
    }
}

impl Drop for HarnessCore {
    #[expect(
        clippy::print_stderr,
        reason = "a drop cannot return the error, and the test's output is where it is read"
    )]
    fn drop(&mut self) {
        let Some(dir) = std::env::var_os(SHOTS_VAR) else {
            return;
        };
        let stem = numbered(stem_of(std::thread::current().name()));
        if let Err(error) = self.leave_last_look(Path::new(&dir), &stem) {
            eprintln!("{SHOTS_VAR}: the last look of {stem} was not written: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_threads_name_the_files() {
        assert_eq!(stem_of(Some("tests::a_click::opens")), "tests__a_click__opens");
        assert_eq!(stem_of(Some("main")), "harness");
        assert_eq!(stem_of(None), "harness");
        assert_eq!(stem_of(Some("a b/c")), "a_b_c");
        let first = numbered("last_look_twice".to_owned());
        let second = numbered("last_look_twice".to_owned());
        assert_eq!(
            (first.as_str(), second.as_str()),
            ("last_look_twice", "last_look_twice-2")
        );
    }
}
