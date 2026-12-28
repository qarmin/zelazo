use std::time::Duration;

use zelazo_app::{Key, Modifiers};
use zelazo_example_file_table::{
    FileTable, Msg, Source, TABLE_KEY, loaded, run,
    scan::{scan, synthetic},
};
use zelazo_test::Harness;
use zelazo_widgets::{SortOrder, TableInput};

fn cell(h: &mut Harness<FileTable>, row: usize, column: &str) -> Option<String> {
    h.tree().expect("a frame");
    h.text(&format!("{TABLE_KEY}-cell-{row}-{column}-text"))
}

#[test]
fn a_scan_finds_every_file_with_its_size_and_kind() {
    let dir = std::env::temp_dir().join(format!("zelazo-file-table-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub/deeper")).unwrap();
    std::fs::write(dir.join("a.TXT"), b"12345").unwrap();
    std::fs::write(dir.join("sub/deeper/b.rs"), b"fn main() {}").unwrap();
    std::fs::write(dir.join("sub/.hidden"), b"").unwrap();
    let mut listing = scan(&dir);
    listing.entries.sort_by(|a, b| a.path.cmp(&b.path));
    let found: Vec<(&str, u64, &str)> = listing
        .entries
        .iter()
        .map(|e| (e.path.as_str(), e.size, e.kind.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("a.TXT", 5, "txt"),
            ("sub/.hidden", 0, ""),
            ("sub/deeper/b.rs", 12, "rs")
        ]
    );
    assert!(listing.entries.iter().all(|entry| entry.modified > 0));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sorting_keeps_the_selection_on_the_same_file_and_a_double_click_opens_it() {
    let mut h = Harness::new(loaded(Source::Synthetic(50_000))).size(820, 560);
    h.assert_clean();
    assert!(
        cell(&mut h, 0, "name").unwrap().starts_with("assets/icons/"),
        "sorted by name at the start"
    );
    h.send(Msg::Table(TableInput::Select {
        row: 3,
        modifiers: Modifiers::NONE,
    }));
    let chosen = cell(&mut h, 3, "name").unwrap();
    h.send(Msg::Table(TableInput::Sort(1)));
    assert_eq!(h.app().table.sort, Some((1, SortOrder::Ascending)));
    let row = h.app().table.selected.unwrap();
    assert_eq!(
        cell(&mut h, row, "name").as_deref(),
        Some(chosen.as_str()),
        "revealed and still selected"
    );
    let smallest = h
        .app()
        .order
        .first()
        .and_then(|&index| h.app().listing.entries.get(index));
    assert_eq!(
        smallest.map(|entry| entry.size),
        Some(0),
        "the first row is the smallest file"
    );
    h.send(Msg::Table(TableInput::Activate(row)));
    assert!(
        h.app().status().contains(&format!("opened {chosen}")),
        "{}",
        h.app().status()
    );
    h.assert_clean();
}

#[test]
fn rescanning_runs_in_the_background_and_shows_the_new_listing() {
    let mut h = Harness::new(FileTable::new(Source::Synthetic(1_000))).size(820, 560);
    h.click("rescan").unwrap();
    assert!(h.app().status().starts_with("Scanning"));
    h.runtime_mut().settle(Duration::from_secs(10));
    assert_eq!(h.app().listing.entries.len(), 1_000);
    assert!(h.app().status().starts_with("1000 files"), "{}", h.app().status());
    assert_eq!(synthetic(3).entries.len(), 3);
}

#[test]
fn the_command_line_writes_a_picture() {
    let dir = std::env::temp_dir().join(format!("zelazo-file-table-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("files.png");
    let args = ["--png", path.to_str().unwrap(), "--synthetic", "100"].map(String::from);
    assert!(run(args).unwrap().starts_with("wrote"));
    std::fs::remove_dir_all(&dir).unwrap();
    run(["--bogus".to_owned()]).unwrap_err();
}

#[test]
fn a_folder_in_the_tree_narrows_the_table_to_its_files() {
    let mut h = Harness::new(loaded(Source::Synthetic(1_000))).size(1000, 600);
    assert_eq!(h.app().order.len(), 1_000);
    let docs = h.app().tree_rows.iter().position(|row| row.id == "docs").unwrap();
    h.send(Msg::Folder(zelazo_widgets::TreeInput::Select(docs)));
    let shown = h.app().order.len();
    assert!(shown > 0 && shown < 1_000, "{shown}");
    assert!(
        h.app()
            .order
            .iter()
            .all(|&i| h.app().listing.entries[i].path.starts_with("docs/"))
    );
    let src = h.app().tree_rows.iter().position(|row| row.id == "src").unwrap();
    h.send(Msg::Folder(zelazo_widgets::TreeInput::Activate(src)));
    assert!(h.app().tree.expanded.contains("src"), "Enter on a folder opens it");
    assert!(h.app().tree_rows.iter().any(|row| row.id == "src/widgets"));
    assert!(
        h.app()
            .order
            .iter()
            .all(|&i| h.app().listing.entries[i].path.starts_with("src/"))
    );
    h.assert_clean();
}

#[test]
fn a_long_folder_name_stays_on_one_line_in_its_tree_row() {
    // "1000000 made-up files (1000000)" is wider than the tree pane: it used to wrap and spill out of the row.
    let mut h = Harness::new(loaded(Source::Synthetic(1_000_000))).size(900, 640);
    h.assert_clean();
    let (row, label) = (h.rect("folders-row-0").unwrap(), h.rect("folders-row-0-label").unwrap());
    assert!(label.height <= row.height, "{label:?} in {row:?}");
}

#[test]
fn every_column_sorts_by_its_value_then_by_path_both_ways() {
    let mut h = Harness::new(loaded(Source::Synthetic(3000)));
    let entries = h.app().listing.entries.clone();
    for column in [2, 0, 1, 3, 2] {
        let mut expected: Vec<usize> = (0..entries.len()).collect();
        expected.sort_by(|&a, &b| {
            let (a, b) = (&entries[a], &entries[b]);
            match column {
                1 => a.size.cmp(&b.size),
                2 => a.kind.cmp(&b.kind),
                3 => a.modified.cmp(&b.modified),
                _ => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.path.cmp(&b.path))
        });
        for order in [SortOrder::Ascending, SortOrder::Descending] {
            if h.app().table.sort != Some((column, order)) {
                h.send(Msg::Table(TableInput::Sort(column)));
            }
            assert_eq!(h.app().table.sort, Some((column, order)));
            let shown: Vec<usize> = match order {
                SortOrder::Ascending => h.app().order.clone(),
                SortOrder::Descending => h.app().order.iter().rev().copied().collect(),
            };
            assert_eq!(shown, expected, "column {column} {order:?}");
        }
    }
}

#[test]
fn letters_go_to_a_file_in_the_table_and_to_a_folder_in_the_tree() {
    let mut h = Harness::new(loaded(Source::Synthetic(1_000))).size(1000, 600);
    h.click("files-row-0").unwrap();
    let typed = |h: &mut Harness<FileTable>, letters: &str| {
        for letter in letters.chars() {
            h.key(Key::Char(letter)).unwrap();
        }
    };
    typed(&mut h, "do");
    let row = h.app().table.selected.unwrap();
    assert!(cell(&mut h, row, "name").unwrap().starts_with("docs/"), "{row}");
    h.click("folders-row-0").unwrap();
    typed(&mut h, "sr");
    assert_eq!(h.app().tree.selected.as_deref(), Some("src"));
    h.assert_clean();
}

#[test]
fn several_files_stay_selected_when_the_table_is_sorted_again() {
    let mut h = Harness::new(loaded(Source::Synthetic(500))).size(820, 560);
    let files = |h: &Harness<FileTable>| {
        let app = h.app();
        let mut files: Vec<usize> = app.table.chosen.rows().map(|row| app.order[row]).collect();
        files.sort_unstable();
        files
    };
    h.click("files-row-2").unwrap();
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    let chosen = files(&h);
    assert_eq!(chosen.len(), 3);
    assert!(h.app().status().ends_with(", 3 selected"), "{}", h.app().status());
    for column in [1, 3, 3, 0] {
        h.send(Msg::Table(TableInput::Sort(column)));
        assert_eq!(files(&h), chosen);
    }
    h.assert_clean();
}

#[test]
fn a_low_window_scrolls_the_page_to_its_end() {
    let mut h = Harness::new(loaded(Source::Synthetic(1_000))).size(360, 300);
    h.assert_clean();
    h.scroll_at(100.0, 20.0, 0.0, 1_000.0).unwrap();
    let status = h.rect("status").unwrap();
    assert!(status.y + status.height <= 300.0, "{status:?}");
}
