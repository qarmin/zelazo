use swash::FontRef;
use swash::shape::ShapeContext;

fn main() {
    let path = std::env::args().nth(1).unwrap_or("/usr/share/fonts/opentype/urw-base35/NimbusSans-Regular.otf".into());
    let data = std::fs::read(path).expect("font");
    let font = FontRef::from_index(&data, 0).expect("font ref");
    let mut cx = ShapeContext::new();
    let mut shaper = cx.builder(font).size(16.0).build();
    shaper.add_str("Hello, floor");
    let mut n = 0;
    shaper.shape_with(|c| n += c.glyphs.len());
    println!("{n} glyphs");
}
