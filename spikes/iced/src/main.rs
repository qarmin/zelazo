use spike_common::{Args, Backend};

fn main() {
    let args = match Args::from_env() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    // Safe: called before any thread is spawned.
    match args.backend {
        Backend::Cpu => unsafe { std::env::set_var("ICED_BACKEND", "tiny-skia") },
        Backend::Gpu => unsafe { std::env::set_var("ICED_BACKEND", "wgpu") },
        Backend::Auto => {}
    }
    spike_iced::probe::install(spike_iced::app::recorder(&args));
    if let Err(e) = spike_iced::app::run(args) {
        eprintln!("iced error: {e}");
        std::process::exit(1);
    }
}
