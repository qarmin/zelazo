use taffy::prelude::*;

fn main() {
    let mut t: TaffyTree<()> = TaffyTree::new();
    let a = t.new_leaf(Style { size: Size { width: length(100.0), height: length(40.0) }, ..Default::default() }).expect("leaf");
    let root = t.new_with_children(Style { display: Display::Flex, size: Size { width: length(400.0), height: length(300.0) }, ..Default::default() }, &[a]).expect("root");
    t.compute_layout(root, Size::MAX_CONTENT).expect("layout");
    println!("{:?}", t.layout(a).expect("layout").size);
}
