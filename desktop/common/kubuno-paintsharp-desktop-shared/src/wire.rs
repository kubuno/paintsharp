//! The REST transport: the shell's token broker underneath, a trait on top for tests.

use serde_json::Value;

/// Everything a call to the Paintsharp API can answer that is not a document.
///
/// The variants exist to be *told apart*: the caller shows [`Error::NotSignedIn`] as « open Kubuno Desktop and
/// sign in », treats [`Error::TooLarge`] as terminal and [`Error::Transport`] as worth another try.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The Kubuno shell has no signed-in account (or its token broker is not running).
    NotSignedIn,
    /// 401: the session is gone (the token refresh itself failed).
    Unauthorized,
    /// 403.
    Forbidden,
    /// 404: no such document, or not ours. `delete` also answers 404 for a document that is not trashed yet.
    NotFound,
    /// 409.
    Conflict(String),
    /// 413: over the body limit (the server accepts up to 64 MiB). Terminal: retrying cannot help.
    TooLarge,
    /// 422: the server refused the input (it answers 422, never 400).
    Validation(String),
    /// Any other non-2xx answer.
    Server { status: u16, code: String, message: String },
    /// The request did not reach the server.
    Transport(String),
    /// A 2xx answer that is not the JSON this client expects.
    Malformed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotSignedIn => write!(f, "not signed in to Kubuno"),
            Error::Unauthorized => write!(f, "the session expired (401)"),
            Error::Forbidden => write!(f, "access denied (403)"),
            Error::NotFound => write!(f, "not found (404)"),
            Error::Conflict(m) => write!(f, "conflict (409): {m}"),
            Error::TooLarge => write!(f, "the document is too large for the server (413)"),
            Error::Validation(m) => write!(f, "refused by the server (422): {m}"),
            Error::Server { status, code, message } => write!(f, "server error {status} {code}: {message}"),
            Error::Transport(m) => write!(f, "network error: {m}"),
            Error::Malformed(m) => write!(f, "unexpected answer: {m}"),
        }
    }
}

impl std::error::Error for Error {}

pub type ApiResult<T> = Result<T, Error>;

impl Error {
    /// The error a non-2xx answer stands for. The server's error body is `{ "error": CODE, "message": TEXT }`.
    pub fn from_response(status: u16, body: &[u8]) -> Self {
        let parsed: Option<Value> = serde_json::from_slice(body).ok();
        let text = |key: &str| parsed.as_ref().and_then(|v| v.get(key)).and_then(Value::as_str).unwrap_or_default().to_string();
        let (code, message) = (text("error"), text("message"));
        match status {
            401 => Error::Unauthorized,
            403 => Error::Forbidden,
            404 => Error::NotFound,
            409 => Error::Conflict(message),
            413 => Error::TooLarge,
            422 => Error::Validation(message),
            _ => Error::Server { status, code, message },
        }
    }
}

/// A server answer, whatever its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json(status: u16, body: &Value) -> Self {
        Self { status, body: serde_json::to_vec(body).unwrap_or_default() }
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body as JSON (`null` when empty), or [`Error::Malformed`].
    pub fn parse(&self) -> ApiResult<Value> {
        if self.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&self.body).map_err(|e| Error::Malformed(format!("unreadable JSON: {e}")))
    }
}

/// How the client reaches the server: one method, so a test double is a closure.
pub trait Wire: Send + Sync {
    /// Sends `method` `path` (the part after the origin, query included) with an optional JSON body.
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Response>;
}

/// The shipping wire: `kubuno_desktop_sync::account_api` (the bearer token borrowed from the shell's broker)
/// for one account.
pub struct SyncWire {
    account: kubuno_desktop_sync::AccountRef,
}

impl SyncWire {
    pub fn new(account: kubuno_desktop_sync::AccountRef) -> Self {
        Self { account }
    }
}

/// The `User-Agent` of the desktop apps.
pub fn user_agent() -> String {
    format!("Kubuno-Paintsharp/{}", env!("CARGO_PKG_VERSION"))
}

impl Wire for SyncWire {
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Response> {
        let headers = vec![("User-Agent".to_string(), user_agent())];
        // A POST without a body still sends `{}` (axum's `Json` extractors refuse an empty body).
        let bytes = match (body, method) {
            (Some(v), _) => Some(serde_json::to_vec(v).map_err(|e| Error::Malformed(e.to_string()))?),
            (None, "POST") => Some(b"{}".to_vec()),
            (None, _) => None,
        };
        match kubuno_desktop_sync::account_api(&self.account).request(method, path, &headers, bytes) {
            Ok(r) => Ok(Response { status: r.status, body: r.body }),
            Err(e) => Err(Error::Transport(e.to_string())),
        }
    }
}

/// Percent-escapes everything but the unreserved characters (an id goes into a path segment).
pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The inverse of [`urlencode`] (`None` when the escapes are broken or the bytes are not UTF-8).
pub fn urldecode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_escaped_and_unescaped() {
        assert_eq!(urlencode("a/b c"), "a%2Fb%20c");
        assert_eq!(urldecode("a%2Fb%20c").as_deref(), Some("a/b c"));
        assert_eq!(urldecode("%zz"), None);
        assert_eq!(urldecode("%4"), None);
        let id = "é-/?#";
        assert_eq!(urldecode(&urlencode(id)).as_deref(), Some(id));
    }

    #[test]
    fn the_status_tells_the_errors_apart() {
        let body = serde_json::to_vec(&json!({ "error": "VALIDATION", "message": "title" })).unwrap_or_default();
        assert_eq!(Error::from_response(422, &body), Error::Validation("title".into()));
        assert_eq!(Error::from_response(404, b""), Error::NotFound);
        assert_eq!(Error::from_response(413, b""), Error::TooLarge);
        assert!(matches!(Error::from_response(500, &body), Error::Server { status: 500, .. }));
    }

    #[test]
    fn an_empty_body_parses_as_null_and_garbage_is_malformed() {
        assert_eq!(Response { status: 200, body: vec![] }.parse(), Ok(Value::Null));
        assert!(matches!(Response { status: 200, body: b"<html>".to_vec() }.parse(), Err(Error::Malformed(_))));
    }
}
