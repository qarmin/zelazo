use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_winit::{Adapter, Event as AccessKitEvent, WindowEvent as AccessKitWindowEvent};
use std::sync::Arc;
use taffy::prelude::*;
use vello::kurbo::{Affine, Rect};
use vello::peniko::{Color, Fill};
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
    window: Arc<Window>,
    adapter: Adapter,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: vello::Renderer,
    scene: vello::Scene,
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

fn svg_demo() -> usize {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="20" fill="#3366cc"/></svg>"##;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("svg");
    let mut pm = tiny_skia::Pixmap::new(64, 64).expect("pixmap");
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pm.as_mut());
    pm.data().len()
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = Arc::new(el.create_window(Window::default_attributes().with_visible(false)).expect("window"));
        let adapter = Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
        window.set_visible(true);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).expect("surface");
        let gpu = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).expect("adapter");
        let (device, queue) = pollster::block_on(gpu.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
        let size = window.inner_size();
        let mut config = surface.get_default_config(&gpu, size.width, size.height).expect("config");
        config.usage |= wgpu::TextureUsages::COPY_DST;
        surface.configure(&device, &config);
        let renderer = vello::Renderer::new(&device, vello::RendererOptions::default()).expect("vello");
        println!("layout {} text {} svg {}", layout_demo(), text_demo(), svg_demo());
        self.gfx = Some(Gfx { window, adapter, surface, device, queue, renderer, scene: vello::Scene::new() });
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
                g.scene.reset();
                g.scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgb8(242, 140, 168), None, &Rect::new(10.0, 10.0, 200.0, 100.0));
                let target = g.device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let params = vello::RenderParams { base_color: Color::BLACK, width: size.width, height: size.height, antialiasing_method: vello::AaConfig::Area };
                g.renderer.render_to_texture(&g.device, &g.queue, &g.scene, &target.create_view(&Default::default()), &params).expect("render");
                let _ = &g.surface;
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
