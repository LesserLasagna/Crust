//! Bounded pure-`std` HTTP/1.1 reader, constant-time Bearer auth, and response writer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::json;

/// Maximum header block size accepted from loopback clients (`16 KiB`).
pub(super) const MAX_HEADER_BYTES: usize = 16 * 1024;
/// Maximum request body size accepted (`1 MiB`).
pub(super) const MAX_BODY_BYTES: usize = 1024 * 1024;
/// Per-connection read/write timeout.
const SOCKET_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HttpRequest {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) authorization: Option<String>,
    pub(super) body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HttpResponse {
    pub(super) status: u16,
    pub(super) reason: &'static str,
    pub(super) content_type: &'static str,
    pub(super) body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ApiError {
    pub(super) status: u16,
    pub(super) error: &'static str,
    pub(super) code: &'static str,
    pub(super) message: String,
}

impl ApiError {
    pub(super) fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: 400,
            error: "bad_request",
            code,
            message: message.into(),
        }
    }

    pub(super) fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: 401,
            error: "unauthorized",
            code: "unauthorized",
            message: message.into(),
        }
    }

    pub(super) fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: 404,
            error: "not_found",
            code,
            message: message.into(),
        }
    }

    pub(super) fn method_not_allowed(allowed: &str) -> Self {
        Self {
            status: 405,
            error: "method_not_allowed",
            code: "method_not_allowed",
            message: format!("Method not allowed; expected {allowed}"),
        }
    }

    pub(super) fn payload_too_large(message: impl Into<String>) -> Self {
        Self {
            status: 413,
            error: "payload_too_large",
            code: "payload_too_large",
            message: message.into(),
        }
    }

    pub(super) fn unprocessable(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: 422,
            error: "unprocessable_entity",
            code,
            message: message.into(),
        }
    }

    pub(super) fn service_unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: 503,
            error: "service_unavailable",
            code,
            message: message.into(),
        }
    }

    pub(super) fn into_response(self) -> HttpResponse {
        let payload = json!({
            "error": self.error,
            "code": self.code,
            "message": self.message,
        });
        let body = serde_json::to_vec(&payload).unwrap_or_else(|_| {
            b"{\"error\":\"internal\",\"code\":\"encode_error\",\"message\":\"error serialization failed\"}"
                .to_vec()
        });
        HttpResponse::json_bytes(self.status, reason_phrase(self.status), body)
    }
}

impl HttpResponse {
    pub(super) fn ok_yaml(body: &[u8]) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type: "application/yaml; charset=utf-8",
            body: body.to_vec(),
        }
    }

    pub(super) fn ok_json(value: &serde_json::Value) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
        Self::json_bytes(200, "OK", body)
    }

    pub(super) const fn ok_png(body: Vec<u8>) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type: "image/png",
            body,
        }
    }

    pub(super) const fn json_bytes(status: u16, reason: &'static str, body: Vec<u8>) -> Self {
        Self {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            body,
        }
    }
}

const fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        422 => "Unprocessable Entity",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

/// Constant-time slice equality check for bearer token comparison.
pub(super) fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let mut diff = left.len() ^ right.len();
    let max_len = left.len().max(right.len());
    for idx in 0..max_len {
        let a = left.get(idx).copied().unwrap_or(0);
        let b = right.get(idx).copied().unwrap_or(0);
        diff |= usize::from(a ^ b);
    }
    diff == 0
}

/// Verifies `Authorization: Bearer <expected>` in constant time.
pub(super) fn is_authorized(header_value: Option<&str>, expected_token: &str) -> bool {
    let Some(raw) = header_value else {
        return false;
    };
    let trimmed = raw.trim();
    let Some((scheme, rest)) = trimmed.split_once(' ') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let supplied = rest.trim();
    constant_time_eq(supplied.as_bytes(), expected_token.as_bytes())
}

fn read_bounded_line(
    reader: &mut BufReader<&TcpStream>,
    total_header_bytes: &mut usize,
) -> Result<String, ApiError> {
    let remaining = MAX_HEADER_BYTES
        .saturating_sub(*total_header_bytes)
        .saturating_add(1);
    let limit = u64::try_from(remaining).unwrap_or(u64::MAX);
    let mut buf = Vec::new();
    let n = reader
        .take(limit)
        .read_until(b'\n', &mut buf)
        .map_err(|err| {
            ApiError::bad_request("io_read_error", format!("Failed reading request: {err}"))
        })?;
    if n == 0 {
        return Err(ApiError::bad_request(
            "unexpected_eof",
            "Connection closed before end of HTTP headers",
        ));
    }
    *total_header_bytes = total_header_bytes.saturating_add(n);
    if *total_header_bytes > MAX_HEADER_BYTES {
        return Err(ApiError::payload_too_large(
            "HTTP headers exceed 16 KiB limit",
        ));
    }
    String::from_utf8(buf)
        .map_err(|_| ApiError::bad_request("invalid_utf8_header", "HTTP headers must be UTF-8"))
}

fn strip_query(target: &str) -> &str {
    target.split_once('?').map_or(target, |(path, _)| path)
}

/// Reads one HTTP/1.1 request cleanly with strict header and body bounds.
pub(super) fn read_request(stream: &TcpStream) -> Result<HttpRequest, ApiError> {
    let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));

    let mut reader = BufReader::new(stream);
    let mut total_header_bytes = 0_usize;
    let request_line = read_bounded_line(&mut reader, &mut total_header_bytes)?;
    let trimmed_line = request_line.trim_end_matches(['\r', '\n']);
    let mut parts = trimmed_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| ApiError::bad_request("malformed_request_line", "Missing HTTP method"))?;
    let target = parts
        .next()
        .ok_or_else(|| ApiError::bad_request("malformed_request_line", "Missing HTTP path"))?;
    let version = parts
        .next()
        .ok_or_else(|| ApiError::bad_request("malformed_request_line", "Missing HTTP version"))?;
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return Err(ApiError::bad_request(
            "malformed_request_line",
            "Unsupported HTTP request line",
        ));
    }

    let mut content_length: Option<usize> = None;
    let mut authorization: Option<String> = None;
    loop {
        let header_line = read_bounded_line(&mut reader, &mut total_header_bytes)?;
        let line = header_line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(ApiError::bad_request(
                "malformed_header",
                "Malformed HTTP header line",
            ));
        };
        let header_name = name.trim();
        let header_val = value.trim();
        if header_name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(ApiError::bad_request(
                "unsupported_transfer_encoding",
                "Transfer-Encoding is not supported; send Content-Length",
            ));
        }
        if header_name.eq_ignore_ascii_case("content-length") {
            let parsed = header_val.parse::<usize>().map_err(|_| {
                ApiError::bad_request("invalid_content_length", "Invalid Content-Length header")
            })?;
            if let Some(prev) = content_length
                && prev != parsed
            {
                return Err(ApiError::bad_request(
                    "conflicting_content_length",
                    "Conflicting Content-Length headers",
                ));
            }
            content_length = Some(parsed);
        } else if header_name.eq_ignore_ascii_case("authorization") {
            authorization = Some(header_val.to_owned());
        }
    }

    let len = content_length.unwrap_or(0);
    if len > MAX_BODY_BYTES {
        return Err(ApiError::payload_too_large(
            "Request body exceeds 1 MiB limit",
        ));
    }
    let mut body = vec![0_u8; len];
    if len > 0 {
        reader.read_exact(&mut body).map_err(|err| {
            ApiError::bad_request("incomplete_body", format!("Failed reading body: {err}"))
        })?;
    }

    Ok(HttpRequest {
        method: method.to_ascii_uppercase(),
        path: strip_query(target).to_owned(),
        authorization,
        body,
    })
}

/// Writes an HTTP/1.1 response with `Connection: close`.
pub(super) fn write_response(stream: &mut TcpStream, response: &HttpResponse) {
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        response.status,
        response.reason,
        response.content_type,
        response.body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !response.body.is_empty() {
        let _ = stream.write_all(&response.body);
    }
    let _ = stream.flush();
}
