use parley::{FontContext, Layout, LayoutContext, StyleProperty};

fn main() {
    let mut font_cx = FontContext::new();
    let mut layout_cx = LayoutContext::new();
    let text = "Hello, floor";
    let mut builder = layout_cx.ranged_builder(&mut font_cx, text, 1.0, true);
    builder.push_default(StyleProperty::FontSize(16.0));
    let mut layout: Layout<()> = builder.build(text);
    layout.break_all_lines(Some(200.0));
    println!("{}x{}", layout.width(), layout.height());
}
