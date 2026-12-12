use vello_cpu::kurbo::Rect;
use vello_cpu::{Pixmap, RenderContext, Resources, color::palette::css};

fn main() {
    let mut ctx = RenderContext::new(256, 256);
    let mut resources = Resources::new();
    ctx.set_paint(css::MAGENTA);
    ctx.fill_rect(&Rect::new(10.0, 10.0, 200.0, 120.0));
    let mut target = Pixmap::new(256, 256);
    ctx.flush();
    ctx.render(&mut target, &mut resources);
    println!("{}", target.data().len());
}
