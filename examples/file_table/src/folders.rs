//! The folder hierarchy of a listing, for the tree next to the table.

use std::collections::BTreeMap;

use zelazo_widgets::{TreeRow, flatten_tree};

use crate::scan::Listing;

/// Id of the folder that holds everything.
pub const ALL: &str = "";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    /// The path relative to the scanned directory; [`ALL`] for the top.
    pub id: String,
    pub name: String,
    pub files: usize,
    pub children: Vec<Self>,
}

#[derive(Default)]
struct Branch {
    files: usize,
    children: BTreeMap<String, Self>,
}

fn into_folder(id: String, name: String, branch: Branch) -> Folder {
    let children = branch
        .children
        .into_iter()
        .map(|(child, branch)| {
            let child_id = if id.is_empty() {
                child.clone()
            } else {
                format!("{id}/{child}")
            };
            into_folder(child_id, child, branch)
        })
        .collect::<Vec<_>>();
    let files = branch.files + children.iter().map(|child| child.files).sum::<usize>();
    Folder {
        id,
        name,
        files,
        children,
    }
}

/// One top folder with every directory of the listing under it, sorted by name; `files` counts everything inside.
pub fn folders(listing: &Listing, top_name: &str) -> Folder {
    let mut top = Branch::default();
    for entry in &listing.entries {
        let mut branch = &mut top;
        let mut parts = entry.path.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                branch.files += 1;
            } else {
                branch = branch.children.entry(part.to_owned()).or_default();
            }
        }
    }
    into_folder(ALL.to_owned(), top_name.to_owned(), top)
}

pub fn folder_rows(top: &Folder, expanded: &std::collections::BTreeSet<String>) -> Vec<TreeRow> {
    flatten_tree(
        std::slice::from_ref(top),
        |folder| &folder.children,
        |folder| folder.id.clone(),
        |folder| format!("{}  ({})", folder.name, folder.files),
        expanded,
    )
}

/// Whether a file at `path` lies under the folder `id`.
pub fn contains(id: &str, path: &str) -> bool {
    id.is_empty() || path.strip_prefix(id).is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Entry;

    fn listing(paths: &[&str]) -> Listing {
        Listing {
            entries: paths
                .iter()
                .map(|path| Entry {
                    path: (*path).to_owned(),
                    size: 1,
                    kind: String::new(),
                    modified: 0,
                })
                .collect(),
            ..Listing::default()
        }
    }

    #[test]
    fn directories_nest_and_count_every_file_inside() {
        let top = folders(
            &listing(&["a.txt", "src/main.rs", "src/ui/view.rs", "src/ui/list.rs", "docs/x.md"]),
            "all",
        );
        assert_eq!(top.files, 5);
        let names: Vec<&str> = top.children.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["docs", "src"]);
        let src = &top.children[1];
        assert_eq!((src.id.as_str(), src.files), ("src", 3));
        assert_eq!((src.children[0].id.as_str(), src.children[0].files), ("src/ui", 2));
    }

    #[test]
    fn a_folder_contains_its_files_but_not_a_folder_with_a_longer_name() {
        assert!(contains("src", "src/main.rs"));
        assert!(contains("src", "src/ui/view.rs"));
        assert!(!contains("src", "srcs/main.rs"));
        assert!(contains(ALL, "anything"));
    }
}
