use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_winit::{Adapter, Event as AccessKitEvent, WindowEvent as AccessKitWindowEvent};
use std::num::NonZeroU32;
use std::rc::Rc;
use taffy::prelude::*;
use vello_cpu::kurbo::Rect;
use vello_cpu::{Pixmap, RenderContext, Resources, color::palette::css};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

struct UserEvent(AccessKitEvent);

impl From<AccessKitEvent> for UserEvent {
    fn from(e: AccessKitEvent) -> Self {
        Self(e)
    }
}

fn a11y_tree() -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_children(vec![NodeId(1)]);
    let mut button = Node::new(Role::Button);
    button.set_label("Press");
    TreeUpdate { nodes: vec![(NodeId(0), root), (NodeId(1), button)], tree: Some(TreeInfo::new(NodeId(0))), tree_id: TreeId::ROOT, focus: NodeId(1) }
}

struct Gfx {
    window: Rc<Window>,
    adapter: Adapter,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    gfx: Option<Gfx>,
}

fn layout_demo() -> f32 {
    let mut t: TaffyTree<()> = TaffyTree::new();
    let a = t.new_leaf(Style { size: Size { width: length(100.0), height: length(40.0) }, ..Default::default() }).expect("leaf");
    let root = t.new_with_children(Style { size: Size { width: length(400.0), height: length(300.0) }, ..Default::default() }, &[a]).expect("root");
    t.compute_layout(root, Size::MAX_CONTENT).expect("layout");
    t.layout(a).expect("layout").size.width
}

fn text_demo() -> f32 {
    let mut font_cx = parley::FontContext::new();
    let mut layout_cx = parley::LayoutContext::new();
    let text = "Hello, floor";
    let mut builder = layout_cx.ranged_builder(&mut font_cx, text, 1.0, true);
    builder.push_default(parley::StyleProperty::FontSize(16.0));
    let mut layout: parley::Layout<()> = builder.build(text);
    layout.break_all_lines(Some(200.0));
    layout.width()
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = Rc::new(el.create_window(Window::default_attributes().with_visible(false)).expect("window"));
        let adapter = Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
        window.set_visible(true);
        let ctx = softbuffer::Context::new(window.clone()).expect("ctx");
        let surface = softbuffer::Surface::new(&ctx, window.clone()).expect("surface");
        println!("layout {} text {}", layout_demo(), text_demo());
        self.gfx = Some(Gfx { window, adapter, surface });
    }

    fn user_event(&mut self, _: &ActiveEventLoop, e: UserEvent) {
        if let (Some(g), AccessKitWindowEvent::InitialTreeRequested) = (&mut self.gfx, e.0.window_event) {
            g.adapter.update_if_active(a11y_tree);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(g) = &mut self.gfx else { return };
        g.adapter.process_event(&g.window, &e);
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => {
                let size = g.window.inner_size();
                let (w, h) = (size.width as u16, size.height as u16);
                let mut ctx = RenderContext::new(w, h);
                let mut resources = Resources::new();
                ctx.set_paint(css::MAGENTA);
                ctx.fill_rect(&Rect::new(10.0, 10.0, 200.0, 100.0));
                let mut target = Pixmap::new(w, h);
                ctx.flush();
                ctx.render(&mut target, &mut resources);
                g.surface.resize(NonZeroU32::new(size.width).expect("w"), NonZeroU32::new(size.height).expect("h")).expect("resize");
                let mut buf = g.surface.buffer_mut().expect("buffer");
                for (dst, px) in buf.iter_mut().zip(target.data()) {
                    *dst = (px.r as u32) << 16 | (px.g as u32) << 8 | px.b as u32;
                }
                buf.present().expect("present");
            }
            _ => {}
        }
    }
}

fn main() {
    let el = EventLoop::<UserEvent>::with_user_event().build().expect("loop");
    let mut app = App { proxy: el.create_proxy(), gfx: None };
    el.run_app(&mut app).expect("run");
}
