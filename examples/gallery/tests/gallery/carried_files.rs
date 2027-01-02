use zelazo_app::Modifiers;
use zelazo_example_gallery::{Msg, still};
use zelazo_test::{Harness, Selector};

#[test]
fn files_of_the_tree_go_to_another_folder_with_their_count_beside_the_pointer() {
    let mut h = Harness::new(still()).size(900, 700);
    h.send(Msg::Page(2));
    let files = |h: &Harness<_>, folder: usize| -> usize {
        let app: &zelazo_example_gallery::Gallery = h.app();
        app.folders[folder].children.len()
    };
    let before = (files(&h, 0), files(&h, 1));
    h.click("folders-row-3").unwrap();
    h.click_with("folders-row-5", Modifiers::SHIFT).unwrap();
    let from = h.rect("folders-row-4").unwrap().center();
    h.press_down(Selector::Point(from.x, from.y)).unwrap();
    let tree = h.rect("folders").unwrap();
    h.drag_to(from.x, tree.bottom() - 30.0).unwrap();
    assert_eq!(
        h.tree()
            .unwrap()
            .node("carried-files-name")
            .and_then(|node| node.name.clone())
            .as_deref(),
        Some("3 files")
    );
    // The next folder is a hundred rows further down: the edge scrolls there.
    let row = h
        .app()
        .tree_rows
        .iter()
        .position(|row| row.id == "folder 0002")
        .unwrap();
    let height = h.rect("folders-row-4").unwrap().height;
    h.scroll("folders", 0.0, height * (row as f32 - 4.0)).unwrap();
    let into = h.rect(format!("folders-row-{row}").as_str()).unwrap().center();
    h.drag_to(into.x, into.y).unwrap();
    h.release(Selector::Point(into.x, into.y)).unwrap();
    assert_eq!((files(&h, 0), files(&h, 1)), (before.0 - 3, before.1 + 3));
    h.assert_clean();
}
