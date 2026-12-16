use vello_cpu::color::palette::css::RED;
use vello_cpu::kurbo::{Circle, Shape};
use vello_cpu::{Pixmap, RenderContext, Resources};

fn main() {
    let mut ctx = RenderContext::new(64, 64);
    ctx.set_paint(RED);
    ctx.fill_path(&Circle::new((32.0, 32.0), 20.0 + std::env::args().count() as f64).to_path(0.1));
    ctx.flush();
    let mut pixmap = Pixmap::new(64, 64);
    ctx.render(&mut pixmap, &mut Resources::new());
    println!("{}", pixmap.data_as_u8_slice().iter().map(|b| u64::from(*b)).sum::<u64>());
}
