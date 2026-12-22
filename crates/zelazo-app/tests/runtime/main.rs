mod fixture;

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use fixture::*;
use zelazo_app::{
    App, Clock, DispatchError, Element, EventData, Live, LiveChange, MessageLog, Runtime, Source, Task, ThreadPool,
    ViewCx,
};
use zelazo_ir::{Code, EventKind, NodeKey, Value};

#[test]
fn an_event_becomes_a_message_updates_the_state_and_rebuilds_the_view() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    assert_eq!(label_text(&runtime), "Count: 0");
    let msg = runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    assert_eq!(msg, Msg::Inc);
    assert_eq!(runtime.app().count, 1);
    assert_eq!(label_text(&runtime), "Count: 1");
    let entry = runtime.log().entries.last().unwrap();
    assert_eq!((entry.seq, &entry.msg), (0, &Msg::Inc));
    assert_eq!(
        entry.source,
        Source::Event {
            key: key("inc"),
            event: EventKind::Press
        }
    );
}

#[test]
fn the_demo_view_has_no_diagnostics_and_validates_as_a_document() {
    let runtime = Runtime::with_inline_executor(Demo::with_second());
    assert!(
        runtime.view_diagnostics().is_empty(),
        "{:?}",
        runtime.view_diagnostics()
    );
    let problems = zelazo_ir::validate(&runtime.document());
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn payloads_reach_the_handlers() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    runtime
        .dispatch(&key("name"), &EventData::Change(Value::Text("Ola".into())))
        .unwrap();
    assert_eq!(runtime.app().name, "Ola");
    runtime
        .dispatch(&key("name"), &EventData::Submit("Ala".into()))
        .unwrap();
    assert_eq!(runtime.app().name, "Ala!");
    runtime
        .dispatch(&key("volume"), &EventData::Change(Value::Number(0.5)))
        .unwrap();
    assert_eq!(runtime.app().volume.to_bits(), 0.5f64.to_bits());
    assert_eq!(
        runtime.node().find(&key("volume")).and_then(|n| n.state.value.clone()),
        Some(Value::Number(0.5))
    );
}

#[test]
fn dispatch_errors_are_typed_and_leave_the_state_alone() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    assert_eq!(
        runtime.dispatch(&key("nope"), &EventData::Press),
        Err(DispatchError::UnknownNode(key("nope")))
    );
    assert_eq!(
        runtime.dispatch(&key("count"), &EventData::Press),
        Err(DispatchError::NoHandler {
            key: key("count"),
            event: EventKind::Press
        })
    );
    assert_eq!(
        runtime.dispatch(&key("dec"), &EventData::Press),
        Err(DispatchError::Disabled(key("dec")))
    );
    assert_eq!(
        runtime.dispatch(&key("name"), &EventData::Press),
        Err(DispatchError::NoHandler {
            key: key("name"),
            event: EventKind::Press
        })
    );
    assert!(runtime.log().is_empty() && runtime.app().count == 0);
    runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    assert!(
        runtime.dispatch(&key("dec"), &EventData::Press).is_ok(),
        "enabled once the count is above zero"
    );
}

#[test]
fn a_task_runs_only_when_pumped_and_its_result_is_logged_as_a_task_message() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    runtime.dispatch(&key("load"), &EventData::Press).unwrap();
    assert_eq!((runtime.pending_tasks(), runtime.app().loaded), (1, None));
    assert_eq!(runtime.pump(), 1);
    assert_eq!((runtime.pending_tasks(), runtime.app().loaded), (0, Some(42)));
    let sources: Vec<&Source> = runtime.log().entries.iter().map(|e| &e.source).collect();
    assert_eq!(
        sources,
        [
            &Source::Event {
                key: key("load"),
                event: EventKind::Press
            },
            &Source::Task
        ]
    );
    assert_eq!(runtime.pump(), 0);
}

#[test]
fn the_thread_pool_delivers_task_results_through_settle() {
    let mut runtime = Runtime::new(Demo::default(), Box::new(ThreadPool::new(2, None)), Clock::default());
    runtime.dispatch(&key("load"), &EventData::Press).unwrap();
    assert_eq!(runtime.settle(Duration::from_secs(10)), 1);
    assert_eq!(runtime.app().loaded, Some(42));
    assert_eq!(runtime.pending_tasks(), 0);
}

#[test]
fn a_panicking_task_is_reported_and_the_application_keeps_working() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    runtime.dispatch(&key("boom"), &EventData::Press).unwrap();
    assert_eq!(runtime.pump(), 0);
    let issue = runtime.task_diagnostics().iter().next().expect("reported");
    assert_eq!(issue.code, Code::TaskPanicked);
    assert!(issue.message.contains("task blew up"), "{}", issue.message);
    runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    assert_eq!(runtime.app().count, 1);
}

#[test]
fn replaying_the_log_reproduces_the_state_without_running_tasks_again() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    runtime.clock().advance(10);
    runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    runtime.clock().advance(5);
    runtime.dispatch(&key("load"), &EventData::Press).unwrap();
    runtime
        .dispatch(&key("name"), &EventData::Change(Value::Text("Ola".into())))
        .unwrap();
    runtime.settle(Duration::from_secs(1));
    runtime.send(Msg::Volume(0.25));
    assert_eq!(runtime.app().loads_started.load(Ordering::SeqCst), 1);

    let json = runtime.log().to_json().unwrap();
    let recorded = MessageLog::<Msg>::from_json(&json).unwrap();
    let fresh = Demo::default();
    let started = Arc::clone(&fresh.loads_started);
    let replayed = Runtime::replay(fresh, &recorded);
    assert_eq!(replayed.app(), runtime.app());
    assert_eq!(replayed.log(), runtime.log());
    assert_eq!(
        started.load(Ordering::SeqCst),
        0,
        "the replayed Load message must not start its task again"
    );
    assert_eq!(replayed.pending_tasks(), 0);
    assert_eq!(replayed.clock().now_ms(), 15);
    assert_eq!(label_text(&replayed), "Count: 1");
}

#[test]
fn a_node_changed_from_outside_is_logged_but_not_replayed() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    runtime.send(Msg::Inc);
    runtime.clock().advance(7);
    let patch = serde_json::json!({"style": {"fill": "color.accent"}});
    runtime.override_node(&key("inc"), patch.clone()).unwrap();
    assert!(runtime.reset_overrides(None));
    assert!(
        !runtime.reset_overrides(None),
        "nothing left to take back is not logged"
    );
    let live = &runtime.log().live;
    assert_eq!(
        live,
        &[
            LiveChange {
                after: 1,
                time_ms: 7,
                change: Live::Patch { key: key("inc"), patch }
            },
            LiveChange {
                after: 1,
                time_ms: 7,
                change: Live::Reset { key: None }
            },
        ]
    );
    let recorded = MessageLog::<Msg>::from_json(&runtime.log().to_json().unwrap()).unwrap();
    assert_eq!(&recorded.live, live);
    let replayed = Runtime::replay(Demo::default(), &recorded);
    assert_eq!(replayed.app(), runtime.app());
    assert!(replayed.log().live.is_empty() && replayed.overrides().is_empty());
}

#[test]
fn the_log_carries_the_clock_so_runs_are_reproducible() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    runtime.send(Msg::Inc);
    runtime.clock().advance(16);
    runtime.send(Msg::Inc);
    runtime.clock().advance(100);
    runtime.send(Msg::Inc);
    let times: Vec<u64> = runtime.log().entries.iter().map(|e| e.time_ms).collect();
    assert_eq!(times, [0, 16, 116]);
}

#[test]
fn focus_moves_tell_both_nodes_and_ignore_a_repeat() {
    let mut runtime = Runtime::with_inline_executor(Demo::with_second());
    runtime.focus(&key("first")).unwrap();
    runtime.focus(&key("second")).unwrap();
    runtime.focus(&key("second")).unwrap();
    assert_eq!(
        runtime.app().focus_events,
        ["focus first", "blur first", "focus second"]
    );
    assert_eq!(runtime.ui().focus, Some(key("second")));
    assert_eq!(
        runtime.focus(&key("missing")),
        Err(DispatchError::UnknownNode(key("missing")))
    );
    runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    assert_eq!(
        runtime.ui().focus,
        Some(key("second")),
        "focus survives a rebuild of the view"
    );
}

#[test]
fn ui_state_of_a_node_that_leaves_the_view_is_forgotten() {
    let mut runtime = Runtime::with_inline_executor(Demo::with_second());
    runtime.focus(&key("second")).unwrap();
    runtime.ui_mut().scroll_by(&key("second"), 0.0, 40.0);
    runtime.ui_mut().scroll_by(&key("first"), 0.0, 10.0);
    runtime.send(Msg::ToggleSecond);
    assert_eq!(runtime.ui().focus, None);
    assert_eq!(
        runtime.ui().scroll.keys().map(NodeKey::as_str).collect::<Vec<_>>(),
        ["first"]
    );
    runtime.send(Msg::ToggleSecond);
    assert!(
        !runtime.ui().scroll.contains_key(&key("second")),
        "a node that comes back starts fresh"
    );
}

#[test]
fn a_view_with_a_handler_the_role_can_never_trigger_is_diagnosed_at_runtime() {
    struct Bad;
    impl App for Bad {
        type Msg = u8;

        fn update(&mut self, _: u8) -> Task<u8> {
            Task::none()
        }

        fn view(&self, _cx: &ViewCx) -> Element<u8> {
            Element::container("root").child(Element::text("label", "x").on_press(1))
        }
    }
    let runtime = Runtime::with_inline_executor(Bad);
    let codes: Vec<Code> = runtime.view_diagnostics().iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::EventNotSupportedByRole]);
}

#[test]
fn a_loop_of_tasks_that_start_tasks_stops_at_the_deadline_or_round_limit() {
    struct Looping;
    impl App for Looping {
        type Msg = u8;

        fn update(&mut self, _: u8) -> Task<u8> {
            Task::run(|| 0)
        }

        fn view(&self, _cx: &ViewCx) -> Element<u8> {
            Element::container("root")
        }
    }
    let mut runtime = Runtime::with_inline_executor(Looping);
    runtime.send(0);
    let applied = runtime.settle(Duration::from_secs(5));
    assert!(applied >= 1000, "it kept going for many rounds: {applied}");
}

struct Padded;

impl App for Padded {
    type Msg = u8;

    fn update(&mut self, _: u8) -> Task<u8> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<u8> {
        let padding = zelazo_ir::Edges::all(cx.space(zelazo_app::Space::Md));
        Element::container("root").layout(zelazo_ir::LayoutStyle {
            padding,
            ..zelazo_ir::LayoutStyle::default()
        })
    }
}

#[test]
fn switching_the_theme_rebuilds_the_view_and_keeps_state_log_and_ui_state() {
    let mut runtime = Runtime::with_inline_executor(Padded);
    runtime.send(1);
    runtime.ui_mut().scroll_by(&key("root"), 0.0, 5.0);
    assert_eq!(runtime.node().layout.padding.top.to_bits(), 12.0f32.to_bits());
    let mut roomy = zelazo_theme::Theme::dark();
    roomy.space.insert("md".into(), 20.0);
    runtime.set_theme(roomy);
    assert_eq!(runtime.node().layout.padding.top.to_bits(), 20.0f32.to_bits());
    assert_eq!(runtime.log().len(), 1);
    assert_eq!(runtime.ui().scroll.len(), 1);
    assert_eq!(runtime.theme().space["md"].to_bits(), 20.0f32.to_bits());
}

#[test]
fn the_ui_store_hands_the_scene_builder_its_interaction() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    assert!(runtime.ui().interaction().is_idle());
    runtime.ui_mut().hover = Some(key("inc"));
    runtime.ui_mut().pressed = Some(key("inc"));
    runtime.focus(&key("first")).unwrap();
    let interaction = runtime.ui().interaction();
    assert_eq!(
        (interaction.hover, interaction.pressed, interaction.focus),
        (Some(key("inc")), Some(key("inc")), Some(key("first")))
    );
    runtime.send(Msg::ToggleSecond);
    assert!(
        runtime.ui().pressed.is_some(),
        "a node that is still in the view keeps its state"
    );
}

mod timers {
    use std::time::Duration;

    use zelazo_app::{App, Clock, Element, Runtime, Source, Task, ThreadPool, ViewCx};

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Typed(u32),
        Search(u32),
    }

    /// Debounced search: every keystroke sets a timer, only the last one's search counts.
    #[derive(Default)]
    struct Search {
        typed: u32,
        searched: Vec<u32>,
    }

    impl App for Search {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) -> Task<Msg> {
            match msg {
                Msg::Typed(n) => {
                    self.typed = n;
                    Task::after(Duration::from_millis(300), Msg::Search(n))
                }
                Msg::Search(n) if n == self.typed => {
                    self.searched.push(n);
                    Task::none()
                }
                Msg::Search(_) => Task::none(),
            }
        }

        fn view(&self, _: &ViewCx) -> Element<Msg> {
            Element::container("root")
        }
    }

    #[test]
    fn timers_fire_on_the_clock_in_order_and_are_logged_as_timers() {
        let mut runtime = Runtime::with_inline_executor(Search::default());
        runtime.send(Msg::Typed(1));
        runtime.clock().advance(100);
        runtime.send(Msg::Typed(2));
        assert_eq!(runtime.next_timer_ms(), Some(300));
        runtime.clock().advance(199);
        assert_eq!(runtime.pump(), 0, "not due yet");
        runtime.clock().advance(1);
        assert_eq!(runtime.pump(), 1, "the first timer, whose search is stale");
        assert!(runtime.app().searched.is_empty());
        runtime.clock().advance(100);
        assert_eq!(runtime.pump(), 1);
        assert_eq!(runtime.app().searched, [2], "only the last keystroke searched");
        assert_eq!(runtime.next_timer_ms(), None);
        assert!(matches!(
            runtime.log().entries.last().map(|e| &e.source),
            Some(Source::Timer)
        ));

        let replayed = Runtime::replay(Search::default(), runtime.log());
        assert_eq!(replayed.app().searched, [2]);
        assert_eq!(replayed.next_timer_ms(), None, "a replay does not set the timers again");
    }

    #[test]
    fn a_window_style_runtime_fires_timers_when_pumped_after_the_clock_moves() {
        let mut runtime = Runtime::new(Search::default(), Box::new(ThreadPool::new(1, None)), Clock::default());
        runtime.send(Msg::Typed(7));
        runtime.clock().set(300);
        assert_eq!(runtime.pump(), 1);
        assert_eq!(runtime.app().searched, [7]);
    }
}

#[test]
fn a_runtime_without_a_log_keeps_no_messages() {
    let mut runtime = Runtime::with_inline_executor(Demo::default());
    assert!(runtime.keeps_log());
    runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    assert_eq!(runtime.log().len(), 1);
    runtime.keep_log(false);
    assert!(runtime.log().is_empty(), "turning it off forgets what was kept");
    runtime.dispatch(&key("inc"), &EventData::Press).unwrap();
    assert_eq!(runtime.app().count, 2);
    assert!(runtime.log().is_empty());
}
