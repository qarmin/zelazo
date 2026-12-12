#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool prints its result"
)]

//! Another program on the desktop, for the window test: `clipboard_probe get` prints the system clipboard,
//! `clipboard_probe set TEXT` puts TEXT there and stays alive, because on X11 a text lives in its owner.

use std::process::ExitCode;

use zelazo_app::Platform;
use zelazo_shell::SystemPlatform;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut clipboard = SystemPlatform::new();
    if !clipboard.is_system() {
        eprintln!("this desktop has no clipboard");
        return ExitCode::from(2);
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["get"] => {
            print!("{}", clipboard.clipboard_text().unwrap_or_default());
            ExitCode::SUCCESS
        }
        ["set", text] => {
            clipboard.set_clipboard_text(text);
            println!("set");
            loop {
                std::thread::park();
            }
        }
        _ => {
            eprintln!("usage: clipboard_probe get | set TEXT");
            ExitCode::from(2)
        }
    }
}
