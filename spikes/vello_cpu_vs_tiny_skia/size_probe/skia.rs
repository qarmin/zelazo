use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

fn main() {
    let mut pixmap = Pixmap::new(64, 64).unwrap();
    pixmap.fill(Color::WHITE);
    let mut paint = Paint::default();
    paint.set_color_rgba8(200, 30, 30, 255);
    let path = PathBuilder::from_circle(32.0, 32.0, 20.0 + std::env::args().count() as f32).unwrap();
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    println!("{}", pixmap.data().iter().map(|b| u64::from(*b)).sum::<u64>());
}
