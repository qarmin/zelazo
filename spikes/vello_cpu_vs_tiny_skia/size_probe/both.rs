use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};
use vello_cpu::color::palette::css::RED;
use vello_cpu::kurbo::{Circle, Shape};
use vello_cpu::{RenderContext, Resources};

fn main() {
    let mut pixmap = Pixmap::new(64, 64).unwrap();
    pixmap.fill(Color::WHITE);
    let mut paint = Paint::default();
    paint.set_color_rgba8(200, 30, 30, 255);
    let path = PathBuilder::from_circle(32.0, 32.0, 20.0 + std::env::args().count() as f32).unwrap();
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    let mut ctx = RenderContext::new(64, 64);
    ctx.set_paint(RED);
    ctx.fill_path(&Circle::new((32.0, 32.0), 20.0).to_path(0.1));
    ctx.flush();
    let mut target = vello_cpu::Pixmap::new(64, 64);
    ctx.render(&mut target, &mut Resources::new());
    println!("{} {}", pixmap.data().len(), target.data_as_u8_slice().iter().map(|b| u64::from(*b)).sum::<u64>());
}
