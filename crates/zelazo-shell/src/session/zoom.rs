//! The application's own zoom over the display's scale, as in browsers and egui: Ctrl and +, - or 0 draw everything
//! larger or smaller, and the layout gets as many fewer or more units.

use zelazo_app::App;

use super::Session;

/// The zoom levels Ctrl + and Ctrl - step through, as browsers have them.
const STEPS: [f32; 13] = [
    SMALLEST, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, LARGEST,
];
const SMALLEST: f32 = 0.5;
const LARGEST: f32 = 3.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Zoom {
    display: f32,
    factor: f32,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            display: 1.0,
            factor: 1.0,
        }
    }
}

impl<A: App> Session<A> {
    /// The scale of the display the window is on; the zoom multiplies it.
    pub fn set_scale(&mut self, scale: f32) {
        self.zoom.display = scale;
        self.apply_zoom();
    }

    pub fn zoom(&self) -> f32 {
        self.zoom.factor
    }

    /// Sets the zoom, kept between the first and the last step; true when it changed.
    pub fn set_zoom(&mut self, factor: f32) -> bool {
        let factor = if factor.is_finite() {
            factor.clamp(SMALLEST, LARGEST)
        } else {
            1.0
        };
        if factor.to_bits() == self.zoom.factor.to_bits() {
            return false;
        }
        self.zoom.factor = factor;
        self.apply_zoom();
        true
    }

    /// The next zoom step up (`larger`) or down from where the zoom is; true when it changed.
    pub fn zoom_step(&mut self, larger: bool) -> bool {
        let now = self.zoom.factor;
        let next = if larger {
            STEPS.iter().copied().find(|step| *step > now + 0.001)
        } else {
            STEPS.iter().rev().copied().find(|step| *step < now - 0.001)
        };
        next.is_some_and(|step| self.set_zoom(step))
    }

    fn apply_zoom(&mut self) {
        let scale = self.zoom.display * self.zoom.factor;
        self.harness_mut().set_scale(scale);
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::{Element, Task, ViewCx};
    use zelazo_protocol::Server;
    use zelazo_test::Harness;

    use super::*;

    struct Page;

    impl App for Page {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, _: &ViewCx) -> Element<()> {
            Element::container("page")
        }
    }

    #[test]
    fn the_zoom_steps_through_its_levels_over_the_display_scale() {
        let mut session = Session::new(Server::new(Harness::new(Page).size(400, 300)));
        session.set_scale(2.0);
        assert!(session.zoom_step(true));
        assert!((session.harness().scale_factor() - 2.2).abs() < 1e-6);
        assert!(session.zoom_step(false) && session.zoom_step(false));
        assert!((session.zoom() - 0.9).abs() < 1e-6);
        session.set_scale(1.0);
        assert!(
            (session.harness().scale_factor() - 0.9).abs() < 1e-6,
            "a new display keeps the zoom"
        );
        assert!(session.set_zoom(9.0));
        assert!((session.zoom() - 3.0).abs() < 1e-6);
        assert!(!session.zoom_step(true), "no step above the last");
        assert!(session.set_zoom(1.0) && !session.set_zoom(1.0));
    }
}
