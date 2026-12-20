//! `crust-mcp` stdio server binary entrypoint.

use std::io::{self, Write};
use std::process::ExitCode;

use crust_mcp::{SERVER_USAGE, ServerCommand, parse_server_args, serve_stdio};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_server_args(&args) {
        Ok(ServerCommand::Help) => {
            let _ = io::stdout().lock().write_all(SERVER_USAGE.as_bytes());
            ExitCode::SUCCESS
        }
        Ok(ServerCommand::Version) => {
            let _ = writeln!(
                io::stdout().lock(),
                "crust-mcp {}",
                crust_core::version::release_version()
            );
            ExitCode::SUCCESS
        }
        Ok(ServerCommand::Serve(cfg)) => match serve_stdio(cfg) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                let _ = writeln!(io::stderr().lock(), "crust-mcp: {err}");
                ExitCode::from(1)
            }
        },
        Err(err) => {
            let _ = writeln!(io::stderr().lock(), "crust-mcp: {err}");
            ExitCode::from(2)
        }
    }
}
