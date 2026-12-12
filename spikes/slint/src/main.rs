use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{ComponentHandle, Model, ModelRc, RenderingState, SharedString, Timer, TimerMode, VecModel};
use spike_common::{Args, Backend, Recorder, Scenario, UiKind, UiMode, page_at, widget_text};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

slint::include_modules!();

fn kind_index(kind: UiKind) -> i32 {
    match kind {
        UiKind::Label => 0,
        UiKind::Button => 1,
        UiKind::Checkbox => 2,
        UiKind::TextEdit => 3,
        UiKind::Slider => 4,
        UiKind::Combo => 5,
        UiKind::Progress => 6,
        UiKind::Switch => 7,
        UiKind::Card => 8,
    }
}

fn scenario_name(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Idle => "idle",
        Scenario::Video => "video",
        Scenario::List => "list",
        Scenario::Editor => "editor",
        Scenario::Widgets => "widgets",
        Scenario::Ui => "ui",
    }
}

fn write(rec: &Recorder, args: &Args) {
    if let Some(out) = &args.out {
        if let Err(error) = rec.write(out, &[]) {
            eprintln!("cannot write {}: {error}", out.display());
        }
    }
}

/// Counts the frames slint actually renders, from just before rendering to just after it, so the frame rate is not the
/// rate of the timer that changes properties (a 1 ms timer fires many times between two renders). The software
/// renderer has no notifier; then each timer tick counts as a frame, which is what it renders under winit.
fn count_renders(window: &slint::Window, rec: &Rc<std::cell::RefCell<Recorder>>) -> bool {
    let in_notifier = rec.clone();
    let counted = window
        .set_rendering_notifier(move |state, _| match state {
            RenderingState::BeforeRendering => in_notifier.borrow_mut().frame_begin(),
            RenderingState::AfterRendering => in_notifier.borrow_mut().frame_end(),
            _ => {}
        })
        .is_ok();
    rec.borrow_mut().note(
        "frame_cpu_covers",
        if counted {
            "rendering, from the BeforeRendering to the AfterRendering notification; the interval is between renders"
        } else {
            "the timer callback only (property updates, no rendering notifier); the interval between callbacks is the frame time"
        },
    );
    counted
}

/// Set once winit asked for the first redraw of the mapped window; slint draws it right away in the same event, so a
/// timer callback that sees it set runs after the first visible frame was presented.
fn watch_first_redraw(window: &slint::Window) -> Rc<Cell<bool>> {
    let drawn = Rc::new(Cell::new(false));
    let in_filter = drawn.clone();
    window.on_winit_window_event(move |_, event| {
        if matches!(event, winit::event::WindowEvent::RedrawRequested) {
            in_filter.set(true);
        }
        EventResult::Propagate
    });
    drawn
}

fn main() {
    let args = match Args::from_env() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    if matches!(args.scenario, Scenario::Video | Scenario::List | Scenario::Editor | Scenario::Widgets) {
        eprintln!("the slint spike runs idle and ui only");
        std::process::exit(3);
    }
    let vulkan = std::env::var("WGPU_BACKEND").is_ok_and(|value| value == "vulkan");
    let renderer = match (args.backend == Backend::Cpu, vulkan) {
        (true, _) => "software",
        (false, true) => "femtovg-wgpu",
        (false, false) => "femtovg",
    };
    if let Err(error) = slint::BackendSelector::new().backend_name("winit".into()).renderer_name(renderer.into()).select() {
        eprintln!("cannot select winit + {renderer}: {error}");
        std::process::exit(1);
    }
    let rec = Rc::new(std::cell::RefCell::new(Recorder::new("slint", scenario_name(args.scenario))));
    rec.borrow_mut().note("backend", format!("slint 1.18.1, winit, renderer {renderer}{}", match renderer { "femtovg" => " (OpenGL)", "femtovg-wgpu" => " (wgpu, Vulkan)", _ => "" }));
    let total = args.duration.as_secs_f64();
    let timer = Timer::default();
    match args.scenario {
        Scenario::Idle => {
            let window = Idle::new().expect("window");
            let rendered = count_renders(window.window(), &rec);
            window.show().expect("show");
            let quit = Timer::default();
            quit.start(TimerMode::SingleShot, args.duration, || {
                let _ = slint::quit_event_loop();
            });
            if !rendered {
                rec.borrow_mut().frame_begin();
                rec.borrow_mut().frame_end();
            }
            window.run().expect("run");
        }
        _ => {
            let window = Main::new().expect("window");
            let count = args.count;
            let model = Rc::new(VecModel::from((0..count).map(|index| SharedString::from(widget_text(args.ui_mode, args.ui_kind, index, 0))).collect::<Vec<_>>()));
            window.set_labels(ModelRc::from(model.clone()));
            window.set_kind(kind_index(args.ui_kind));
            let rendered = count_renders(window.window(), &rec);
            let drawn = watch_first_redraw(window.window());
            window.show().expect("show");
            let mut measuring = false;
            let (weak, rec_in_timer, args_in_timer) = (window.as_weak(), rec.clone(), args.clone());
            let mut frame = 0_u64;
            let mut last_page = 0;
            timer.start(TimerMode::Repeated, Duration::from_millis(1), move || {
                let Some(window) = weak.upgrade() else { return };
                let mut rec = rec_in_timer.borrow_mut();
                if !measuring {
                    if !drawn.get() {
                        return;
                    }
                    let first_frame_ms = rec.elapsed_secs() * 1e3;
                    rec.note("first_frame_ms", format!("{first_frame_ms:.0}"));
                    rec.note("clock", "restarted after the first visible frame; startup is not in the numbers");
                    rec.restart();
                    measuring = true;
                }
                let t = rec.elapsed_secs();
                if t >= total {
                    write(&rec, &args_in_timer);
                    let _ = slint::quit_event_loop();
                    return;
                }
                frame += 1;
                let (mode, kind) = (args_in_timer.ui_mode, args_in_timer.ui_kind);
                let page = page_at(mode, t);
                let switched = mode == UiMode::Switch && page != last_page;
                last_page = page;
                rec.set_phase(if switched { "after_switch" } else { "steady" });
                if !rendered {
                    rec.frame_begin();
                }
                let shown = if mode == UiMode::Switch && page == 1 { UiKind::Label } else { kind };
                window.set_kind(kind_index(shown));
                window.set_frame(frame as i32);
                window.set_progress(if mode == UiMode::Progress { (t * 0.5 % 1.0) as f32 } else { 0.4 });
                if mode == UiMode::Full {
                    for index in 0..model.row_count() {
                        model.set_row_data(index, SharedString::from(widget_text(mode, shown, index, frame)));
                    }
                    let shade = (frame * 5 % 60) as u8;
                    window.set_shade(slint::Color::from_rgb_u8(20 + shade, 24, 30));
                }
                if !rendered {
                    rec.frame_end();
                }
            });
            window.run().expect("run");
        }
    }
    write(&rec.borrow(), &args);
}
