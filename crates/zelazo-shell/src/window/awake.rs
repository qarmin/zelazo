use winit::{event_loop::ActiveEventLoop, window::Window};
use zelazo_app::App;

use super::Handler;

impl<A: App> Handler<A> {
    /// Keeps the screen on while the application wants it and one of its windows can be seen.
    pub(super) fn follow_awake(&mut self, event_loop: &ActiveEventLoop) {
        let harness = self.session.harness();
        let wanted = self
            .awake
            .wanted(harness.runtime().updates(), || harness.runtime().app().keep_awake());
        let own = self.gfx.as_ref().map(|gfx| (&self.visibility, &*gfx.window));
        let others = self.places.iter().filter_map(super::extra::Place::sight);
        let seen: Option<&Window> = own
            .into_iter()
            .chain(others)
            .find(|(visibility, _)| wanted && !visibility.hidden())
            .map(|(_, window)| window);
        self.awake.hold_for(event_loop, seen, &self.options.title);
        self.session.counters.keeps_awake = self.awake.is_holding();
    }
}
