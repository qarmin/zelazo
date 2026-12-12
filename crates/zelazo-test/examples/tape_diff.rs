//! How an animation changed between two tapes of it (`--png a.png --tape a.tape.json` of any zelazo application):
//! `cargo run -p zelazo-test --example tape_diff -- before.json after.json [--json] [--px 0.5] [--levels 2] [--ms 0] [--degrees 0.5]`.
//! Exit code 1 when they differ beyond the tolerances.
use std::process::ExitCode;

use zelazo_test::{Tape, Tolerance};

const USAGE: &str = "usage: tape_diff BEFORE.json AFTER.json [--json] [--px PIXELS] [--levels LEVELS] [--ms MILLISECONDS] [--degrees DEGREES]";

fn load(path: &str) -> Result<Tape, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{path} is not an animation tape: {error}"))
}

fn number<T: std::str::FromStr>(flag: &str, value: Option<&String>) -> Result<T, String> {
    value
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("{flag} needs a number\n{USAGE}"))
}

fn run(args: &[String]) -> Result<bool, String> {
    let mut files = Vec::new();
    let mut tolerance = Tolerance::default();
    let mut json = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--px" => tolerance.px = number(arg, rest.next())?,
            "--levels" => tolerance.levels = number(arg, rest.next())?,
            "--ms" => tolerance.ms = number(arg, rest.next())?,
            "--degrees" => tolerance.degrees = number(arg, rest.next())?,
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}\n{USAGE}")),
            file => files.push(file),
        }
    }
    let [before, after] = files.as_slice() else {
        return Err(USAGE.to_owned());
    };
    let diff = load(before)?.compare(&load(after)?, tolerance);
    let text = if json {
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
