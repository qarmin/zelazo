use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping};

fn main() {
    let mut fs = FontSystem::new();
    let mut buf = Buffer::new(&mut fs, Metrics::new(16.0, 20.0));
    buf.set_size(Some(200.0), Some(100.0));
    buf.set_text("Hello, floor", &Attrs::new(), Shaping::Advanced, None);
    buf.shape_until_scroll(&mut fs, false);
    println!("{}", buf.layout_runs().count());
}
