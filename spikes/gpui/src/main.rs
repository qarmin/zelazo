mod editor;
#[cfg(test)]
mod form;
mod harness;
mod idle;
mod list;
mod list_table;
mod video;
mod widgets;

use gpui::{App, AppContext as _, Bounds, Window, WindowBounds, WindowOptions, point, px, size};
use gpui_component::{Root, Theme, ThemeMode};
use gpui_platform::application;
use harness::Harness;
use spike_common::{Args, Backend, Scenario, StreamHandle, frames::FrameRing};
use std::borrow::Cow;

const SANS_FONT: &[u8] = include_bytes!("../assets/NotoSans-Regular.ttf");
const MONO_FONT: &[u8] = include_bytes!("../assets/FiraMono-Medium.ttf");

fn main() {
    let args = match Args::from_env() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if args.backend == Backend::Cpu {
        eprintln!("gpui has no CPU renderer (wgpu only; lavapipe is a Vulkan driver, selected by --backend auto|gpu)");
        std::process::exit(3);
    }
    let streams = if args.scenario == Scenario::Video {
        let ring = FrameRing::generate(args.width, args.height);
        (0..args.streams).map(|i| StreamHandle::spawn(ring.clone(), args.fps, i)).collect()
    } else {
        Vec::new()
    };
    let harness = Harness::new(args, streams);
    {
        let mut r = harness.rec.borrow_mut();
        r.note("backend", "wgpu (Vulkan, adapter chosen by gpui)");
        r.note("frame_cpu_covers", "root view render() through layout/prepaint/paint up to a trailing canvas element; excludes wgpu rasterization+present");
    }
    application().with_assets(gpui_kit_assets::Assets).run(move |cx: &mut App| {
        cx.text_system().add_fonts(vec![Cow::Borrowed(SANS_FONT), Cow::Borrowed(MONO_FONT)]).expect("fonts");
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let theme = Theme::global_mut(cx);
        theme.font_family = "Noto Sans".into();
        theme.mono_font_family = "Fira Mono".into();
        harness.schedule_exit(cx);
        let bounds = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(1600.0), px(900.0)) };
        let h = harness.clone();
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() }, move |w, cx| {
            h.enable_devtools(w, cx);
            let view = scenario_view(&h, w, cx);
            cx.new(|cx| Root::new(view, w, cx))
        })
        .expect("open window");
        cx.activate(true);
    });
}

fn scenario_view(h: &Harness, w: &mut Window, cx: &mut App) -> gpui::AnyView {
    match h.args.scenario {
        Scenario::Idle => idle::build(h, w, cx),
        Scenario::Video => video::build(h, w, cx),
        Scenario::List if std::env::var_os("GPUI_LIST_TABLE").is_some() => list_table::build(h, w, cx),
        Scenario::List => list::build(h, w, cx),
        Scenario::Editor => editor::build(h, w, cx),
        Scenario::Widgets => widgets::build(h, w, cx),
        Scenario::Ui => {
            eprintln!("the gpui spike has no ui scenario yet");
            std::process::exit(3);
        }
    }
}
#[cfg(test)]
mod tests;
