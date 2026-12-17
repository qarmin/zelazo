#![expect(clippy::print_stderr, reason = "a command line tool prints its error")]

//! The gallery on a Linux console without a display server (DRM/KMS or `/dev/fb0`, and libinput); run it from a
//! virtual terminal or with the compositor stopped. `ZELAZO_KMS_ROTATION=270` turns it as weston's `rotate-270`.
use std::process::ExitCode;

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    use zelazo_example_gallery::still;
    use zelazo_kms::{KmsOptions, run_app};
    use zelazo_protocol::Server;

    match run_app(still(), &KmsOptions::default(), Server::new) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() -> ExitCode {
    eprintln!("error: the console gallery runs on Linux only");
    ExitCode::FAILURE
}
