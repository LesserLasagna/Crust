//! `crust-cli` binary entrypoint delegating to [`crust_cli::run`].

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let code = crust_cli::run(&args, &mut stdout, &mut stderr);
    ExitCode::from(code)
}
