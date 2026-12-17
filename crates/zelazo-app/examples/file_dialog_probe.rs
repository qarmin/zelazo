#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool prints its result"
)]

//! The system's file chooser alone, for the window tests: `file_dialog_probe open|multiple|save|directory TITLE [DIR]`
//! shows it and prints the chosen paths one a line (nothing when cancelled).

use std::process::ExitCode;

use zelazo_app::FileDialog;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(mode), Some(title)) = (args.first(), args.get(1)) else {
        eprintln!("usage: file_dialog_probe open|multiple|save|directory TITLE [DIRECTORY]");
        return ExitCode::from(2);
    };
    let mut dialog = FileDialog::new(title.as_str()).filter("Text", &["txt"]);
    if let Some(directory) = args.get(2) {
        dialog = dialog.directory(directory);
    }
    dialog = match mode.as_str() {
        "open" => dialog,
        "multiple" => dialog.multiple(),
        "save" => dialog.save(),
        "directory" => dialog.pick_directory(),
        other => {
            eprintln!("unknown mode {other:?}");
            return ExitCode::from(2);
        }
    };
    match dialog.show() {
        Ok(paths) => {
            for path in paths {
                println!("{}", path.display());
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
