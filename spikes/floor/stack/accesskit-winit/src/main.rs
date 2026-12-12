use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_winit::{Adapter, Event as AccessKitEvent, WindowEvent as AccessKitWindowEvent};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

const ROOT: NodeId = NodeId(0);
const BUTTON: NodeId = NodeId(1);

struct UserEvent(AccessKitEvent);

impl From<AccessKitEvent> for UserEvent {
    fn from(e: AccessKitEvent) -> Self {
        Self(e)
    }
}

fn tree() -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_children(vec![BUTTON]);
    let mut button = Node::new(Role::Button);
    button.set_label("Press");
    TreeUpdate { nodes: vec![(ROOT, root), (BUTTON, button)], tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: BUTTON }
}

struct App {
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    state: Option<(Window, Adapter)>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let window = el.create_window(Window::default_attributes().with_visible(false)).expect("window");
        let adapter = Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
        window.set_visible(true);
        self.state = Some((window, adapter));
    }

    fn user_event(&mut self, _: &ActiveEventLoop, e: UserEvent) {
        if let (Some((_, adapter)), AccessKitWindowEvent::InitialTreeRequested) = (&mut self.state, e.0.window_event) {
            adapter.update_if_active(tree);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, e: WindowEvent) {
        if let Some((window, adapter)) = &mut self.state {
            adapter.process_event(window, &e);
        }
        if matches!(e, WindowEvent::CloseRequested) {
            el.exit();
        }
        let _ = id;
    }
}

fn main() {
    let el = EventLoop::<UserEvent>::with_user_event().build().expect("loop");
    let mut app = App { proxy: el.create_proxy(), state: None };
    el.run_app(&mut app).expect("run");
}
