//! Entry point for the payments engine.

use std::env;
use std::io::Write;
use std::process::ExitCode;

use payments::csv::run;

fn main() -> ExitCode {
    let path = match (env::args_os().nth(1), env::args_os().nth(2)) {
        (Some(path), None) => path,
        _ => {
            let mut stderr = std::io::stderr().lock();
            let _ = writeln!(stderr, "usage: payments <tx.csv>");
            return ExitCode::from(2);
        }
    };

    match run(path.as_ref(), &mut std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let mut stderr = std::io::stderr().lock();
            let _ = writeln!(stderr, "error: {error}");
            ExitCode::FAILURE
        }
    }
}
