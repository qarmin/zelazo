//! What changed between two tree dumps of a screen (`--png a.png --tree a.json` of any zelazo application):
//! `cargo run -p zelazo-test --example tree_diff -- before.json after.json [--json]`. Exit code 1 when they differ.
use std::process::ExitCode;

use zelazo_test::TreeDump;

fn load(path: &str) -> Result<TreeDump, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{path} is not a tree dump: {error}"))
}

fn run(args: &[String]) -> Result<bool, String> {
    let (files, flags): (Vec<&String>, Vec<&String>) = args.iter().partition(|arg| !arg.starts_with("--"));
    let [before, after] = files.as_slice() else {
        return Err("usage: tree_diff BEFORE.json AFTER.json [--json]".to_owned());
    };
    let diff = load(before)?.diff(&load(after)?);
    let text = if flags.iter().any(|flag| *flag == "--json") {
        serde_json::to_string_pretty(&diff).map_err(|error| error.to_string())?
    } else {
        diff.to_string()
    };
    #[expect(clippy::print_stdout, reason = "the answer of a command line tool")]
    {
        println!("{text}");
    }
    Ok(diff.is_empty())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            #[expect(clippy::print_stderr, reason = "the complaint of a command line tool")]
            {
                eprintln!("{message}");
            }
            ExitCode::from(2)
        }
    }
}
