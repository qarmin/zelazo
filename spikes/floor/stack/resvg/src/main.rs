fn main() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="20" fill="#3366cc"/></svg>"##;
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).expect("svg");
    let mut pm = resvg::tiny_skia::Pixmap::new(64, 64).expect("pixmap");
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pm.as_mut());
    println!("{}", pm.data().len());
}
