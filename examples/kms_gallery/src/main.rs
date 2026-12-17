#![expect(clippy::print_stderr, reason = "a command line tool prints its error")]

//! The gallery on a Linux console without a display server (DRM/KMS and libinput); run it from a virtual terminal.
use std::process::ExitCode;

use zelazo_example_gallery::still;
use zelazo_kms::{KmsOptions, run_app};
use zelazo_protocol::Server;

fn main() -> ExitCode {
    match run_app(still(), &KmsOptions::default(), Server::new) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
