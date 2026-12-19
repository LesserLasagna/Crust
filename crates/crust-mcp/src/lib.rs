//! Model Context Protocol (`MCP`) JSON-RPC 2.0 stdio server backed strictly by `crust-cli --json`.

mod protocol;
mod runner;
mod tools;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

pub use runner::{CliConfig, CliResult, CliRunner, SubprocessRunner};

/// Usage text displayed for `--help` / `-h`.
pub const SERVER_USAGE: &str = "\
Usage: crust-mcp [OPTIONS]

Options:
  --cli <path>          Path to crust-cli binary (default: crust-cli)
  --file <path.png>     Default target PNG file passed to crust-cli
  --session <path.json> Default session file passed to crust-cli
  --url <base-url>      Default loopback server URL passed to crust-cli
  --token <bearer>      Default Bearer token passed to crust-cli
  --timeout-ms <ms>     Per-command subprocess timeout in milliseconds (default: 15000)
  -h, --help            Print help message
  -V, --version         Print version
";

/// Parsed server startup action from CLI flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerCommand {
    /// Print [`SERVER_USAGE`] and exit 0.
    Help,
    /// Print crate version line and exit 0.
    Version,
    /// Run the stdio JSON-RPC server using the parsed [`CliConfig`].
    Serve(CliConfig),
}

/// Parses `crust-mcp` server CLI arguments into a [`ServerCommand`].
///
/// # Errors
/// Returns a diagnostic string when unknown flags or invalid option values are given.
pub fn parse_server_args(args: &[String]) -> Result<ServerCommand, String> {
    let mut cfg = CliConfig::default();
    let mut idx = 0;
    while let Some(arg) = args.get(idx) {
        idx += 1;
        match arg.as_str() {
            "-h" | "--help" => return Ok(ServerCommand::Help),
            "-V" | "--version" => return Ok(ServerCommand::Version),
            "--cli" => cfg.cli_bin = PathBuf::from(take_val(args, &mut idx, "--cli")?),
            "--file" => cfg.default_file = Some(take_val(args, &mut idx, "--file")?.to_owned()),
            "--session" => {
                cfg.default_session = Some(take_val(args, &mut idx, "--session")?.to_owned());
            }
            "--url" => cfg.default_url = Some(take_val(args, &mut idx, "--url")?.to_owned()),
            "--token" => cfg.default_token = Some(take_val(args, &mut idx, "--token")?.to_owned()),
            "--timeout-ms" => {
                let raw = take_val(args, &mut idx, "--timeout-ms")?;
                let ms = raw
                    .parse::<u64>()
                    .map_err(|_| "--timeout-ms must be an integer >= 1".to_owned())?;
                if ms == 0 {
                    return Err("--timeout-ms must be >= 1".to_owned());
                }
                cfg.timeout = Duration::from_millis(ms);
            }
            other => return Err(format!("Unknown option '{other}'")),
        }
    }
    Ok(ServerCommand::Serve(cfg))
}

fn take_val<'a>(args: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let val = args
        .get(*idx)
        .ok_or_else(|| format!("{flag} requires a value"))?;
    *idx += 1;
    Ok(val.as_str())
}

/// Runs the MCP JSON-RPC 2.0 server loop against arbitrary `reader` and `writer` streams.
///
/// # Errors
/// Returns an error string if reading or writing the stdio streams fails.
pub fn serve_io<R: BufRead, W: Write, C: CliRunner>(
    reader: R,
    writer: &mut W,
    runner: &C,
) -> Result<(), String> {
    protocol::serve_loop(reader, writer, runner)
}

/// Runs the MCP JSON-RPC 2.0 server on process stdin/stdout using [`SubprocessRunner`].
///
/// # Errors
/// Returns an error string if stdio I/O fails.
pub fn serve_stdio(config: CliConfig) -> Result<(), String> {
    let runner = SubprocessRunner::new(config);
    let stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    serve_io(stdin, &mut stdout, &runner)
}

#[cfg(test)]
mod tests;
