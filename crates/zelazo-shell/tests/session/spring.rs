//! A window tells why it draws, and a box pulled past its end asks for the frames that bring it back.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, NodeKey, Overflow, Role, Size};
use zelazo_protocol::Server;
use zelazo_shell::{Finger, Session};
use zelazo_test::{Harness, Reason};

struct Elastic;

impl App for Elastic {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let sized = |height| LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(height),
            },
            overflow_y: Overflow::Scroll,
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        Element::new("list", Role::ScrollView)
            .layout(sized(100.0))
            .drag_scrolls_elastic(None)
            .child(Element::text("tall", "Tall").layout(sized(400.0)))
    }
}

#[test]
fn a_box_pulled_past_its_end_springs_back_in_a_window_nobody_touches() {
    let mut session = Session::new(Server::new(Harness::new(Elastic).size(200, 200).incremental()));
    session.paint().unwrap();
    session.harness_mut().take_frame_causes();
    session.set_time(1000);
    session.touch(1, Finger::Down, (50.0, 20.0), 1000);
    for (step, at) in [(1_u8, 1100), (2, 1200), (3, 1300)] {
        session.set_time(at);
        session.touch(1, Finger::Moved, (50.0, 20.0 + 20.0 * f32::from(step)), at);
        session.paint().unwrap();
    }
    session.set_time(1500);
    session.touch(1, Finger::Up, (50.0, 80.0), 1500);
    session.paint().unwrap();
    session.harness_mut().take_frame_causes();
    let mut frames = 0;
    while let Some(now) = session.next_timer_ms() {
        assert!(now > 1500 + 16 * frames, "the window does not wake for nothing: {now}");
        session.set_time(now);
        assert!(session.needs_frame(), "the spring moves at {now}");
        session.paint().unwrap();
        let causes = session.harness_mut().take_frame_causes();
        assert_eq!(causes.reasons, [Reason::Spring]);
        assert_eq!(causes.moving, [NodeKey::new("list")]);
        frames += 1;
        assert!(now < 5000, "it comes to rest");
    }
    assert!(frames > 5, "{frames} frames");
}
