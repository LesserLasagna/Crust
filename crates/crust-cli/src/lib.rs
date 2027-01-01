//! Full-coverage Crust Paint CLI supporting live `OpenAPI` HTTP and offline `--file` modes.

mod cli;
mod headless;
mod live;

use std::io::Write;

use serde_json::json;

use cli::{Command, USAGE, parse_args};
use headless::execute_headless;
use live::{
    CliOutput, OPENAPI_YAML, command_to_request, execute_live, execute_update_check,
    version_metadata_json,
};

/// Encoded HTTP request produced by `crust-cli` for a live `crust-api` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveHttpRequest {
    /// HTTP method (`"GET"` or `"POST"`).
    pub method: &'static str,
    /// Versioned request path (for example `"/v1/canvas/new"`).
    pub path: &'static str,
    /// Optional JSON request body.
    pub body: Option<serde_json::Value>,
}

/// Parses `args` and returns the HTTP request `crust-cli` sends in live mode.
///
/// Returns `Ok(None)` for local-only commands (`--help`, `version`, `openapi`).
///
/// # Errors
///
/// Returns the CLI usage/validation error message when `args` cannot be parsed.
pub fn encode_live_request(args: &[String]) -> Result<Option<LiveHttpRequest>, String> {
    let parsed = parse_args(args).map_err(|err| err.0)?;
    Ok(
        command_to_request(&parsed.command).map(|(method, path, body)| LiveHttpRequest {
            method,
            path,
            body,
        }),
    )
}

/// Runs `crust-cli` with raw argument strings, writing output to `out` and errors to `err`.
///
/// Returns deterministic process exit codes:
/// - `0`: success
/// - `1`: runtime, HTTP/API, or file I/O failure
/// - `2`: invalid CLI usage or argument validation failure
pub fn run(args: &[String], out: &mut impl Write, err: &mut impl Write) -> u8 {
    let parsed = match parse_args(args) {
        Ok(p) => p,
        Err(usage_err) => {
            let _ = writeln!(err, "crust-cli: {usage_err}");
            return 2;
        }
    };

    let result = match parsed.command {
        Command::Help => {
            let _ = out.write_all(USAGE.as_bytes());
            return 0;
        }
        Command::VersionFlag => Ok(CliOutput::Text(format!(
            "crust-cli {}\n",
            crust_core::version::release_version()
        ))),
        Command::Version => Ok(CliOutput::Json(version_metadata_json())),
        Command::OpenApi => {
            if parsed.opts.json {
                Ok(CliOutput::Json(json!({
                    "openapi": "3.1.0",
                    "yaml": OPENAPI_YAML,
                })))
            } else {
                Ok(CliOutput::Text(OPENAPI_YAML.to_owned()))
            }
        }
        Command::UpdateCheck => execute_update_check(&parsed.opts),
        ref cmd => match parsed.opts.file.as_deref() {
            Some(file) => execute_headless(cmd, file, parsed.opts.json),
            None => execute_live(cmd, &parsed.opts),
        },
    };

    match result {
        Ok(payload) => write_output(payload, parsed.opts.json, out, err),
        Err(runtime_err) => {
            let _ = writeln!(err, "crust-cli: {runtime_err}");
            1
        }
    }
}

fn write_output(
    payload: CliOutput,
    json_mode: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> u8 {
    let write_res = match payload {
        CliOutput::Json(val) => {
            if json_mode {
                let text = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_owned());
                writeln!(out, "{text}")
            } else {
                writeln!(out, "{}", format_human_summary(&val))
            }
        }
        CliOutput::Text(text) => out.write_all(text.as_bytes()),
        CliOutput::Bytes(bytes) => out.write_all(&bytes),
    };
    if let Err(io_err) = write_res {
        let _ = writeln!(err, "crust-cli: failed writing stdout: {io_err}");
        return 1;
    }
    0
}

fn format_human_summary(val: &serde_json::Value) -> String {
    if let Some(msg) = val.get("message").and_then(serde_json::Value::as_str) {
        return msg.to_owned();
    }
    serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string())
}

#[cfg(test)]
mod tests;
