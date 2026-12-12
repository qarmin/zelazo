use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

fn main() {
    let mut pm = Pixmap::new(256, 256).expect("pixmap");
    pm.fill(Color::WHITE);
    let mut paint = Paint::default();
    paint.set_color_rgba8(50, 100, 200, 255);
    paint.anti_alias = true;
    let path = PathBuilder::from_circle(128.0, 128.0, 80.0).expect("path");
    pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    println!("{}", pm.data().iter().map(|&b| b as u64).sum::<u64>());
}
