mod debug;
mod editor;
mod form;
mod harness;
mod idle;
mod list;
mod ui_scene;
mod video;
#[cfg(test)]
mod tests;
mod widgets;

use std::sync::OnceLock;

use rune::{App, AppSpec};
use spike_common::{Args, Backend, Scenario};

pub static ARGS: OnceLock<Args> = OnceLock::new();

pub fn args() -> &'static Args {
    ARGS.get().expect("args are set in main")
}

pub const WINDOW: (f32, f32) = (1600.0, 900.0);

pub fn run<S: 'static>(spec: AppSpec<S>) {
    let argv: Vec<String> = std::env::var("SPIKE_RUNE_ARGV").map(|v| v.split_whitespace().map(String::from).collect()).unwrap_or_default();
    App::new(spec).args(argv).on_frame_encoded(harness::on_encoded).on_frame_drawn(|rt| debug::on_drawn(rt, harness::elapsed())).run();
}

fn main() {
    let args = match Args::from_env() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if args.backend == Backend::Cpu {
        eprintln!("rune has no CPU renderer: it is wgpu only (lavapipe works as a Vulkan driver, which is not a CPU backend)");
        std::process::exit(3);
    }
    harness::init(&args);
    let scenario = args.scenario;
    ARGS.set(args).expect("set once");
    match scenario {
        Scenario::Idle => idle::run(),
        Scenario::Video => video::run(),
        Scenario::List => list::run(),
        Scenario::Editor => editor::run(),
        Scenario::Widgets => widgets::run(),
        Scenario::Ui => ui_scene::run(),
    }
    std::process::exit(0);
}
