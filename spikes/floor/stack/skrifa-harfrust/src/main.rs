use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};
use skrifa::{FontRef, MetadataProvider};

fn main() {
    let path = std::env::args().nth(1).unwrap_or("/usr/share/fonts/opentype/urw-base35/NimbusSans-Regular.otf".into());
    let data = std::fs::read(path).expect("font");
    let sk = FontRef::new(&data).expect("font ref");
    let hb = Font::new(data.clone(), 0).expect("hb font");
    let shaper_font = ShaperFont::new(&hb);
    let mut buf = Buffer::new();
    buf.push_str("Hello, floor");
    buf.guess_segment_properties();
    harfrust::shape(&shaper_font, &mut buf, ShapeOptions::new()).expect("shape");
    println!("{} glyphs, {} charmap entries", buf.len(), sk.charmap().mappings().count());
}
